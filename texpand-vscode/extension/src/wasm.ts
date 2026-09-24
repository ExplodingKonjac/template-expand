import * as fs from 'fs';
import * as vscode from 'vscode';
import * as path from 'path';
import { Wasm } from '@vscode/wasm-wasi/v1';

let wasmApi: Wasm | undefined;
let compiledModule: WebAssembly.Module | undefined;

async function getWasm(): Promise<Wasm> {
    if (!wasmApi) {
        wasmApi = await Wasm.load();
    }
    return wasmApi;
}

async function getModule(api: Wasm, context: vscode.ExtensionContext): Promise<WebAssembly.Module> {
    if (!compiledModule) {
        const wasmUri = vscode.Uri.joinPath(context.extensionUri, 'pkg', 'texpand-vscode.wasm');
        compiledModule = await api.compile(wasmUri);
        console.log('[texpand] WASM module compiled (cached)');
    }
    return compiledModule;
}

export interface ExpandOptions {
    compress: boolean;
    includePaths: string[];
}

/// The WASI mount point reserved for host roots outside the workspace folder.
const EXTERNAL_MOUNT_ROOT = '/texpand-external';

/// Split a platform-separated path into its segments.
///
/// `path.relative` is platform-separated — on Windows `rel` is `src\main.cpp` —
/// and `path.posix.join` treats a backslash as an ordinary character, which
/// produced a single WASI component named `src\main.cpp`. That path's POSIX
/// parent is `/workspace`, not `/workspace/src`, so every include resolved
/// relative to the includer's directory looked one level too high.
function posixSegments(rel: string): string[] {
    return rel.split(/[\\/]+/).filter((segment) => segment.length > 0);
}

/// Maps host paths into the WASI file system, registering a mount point for
/// every host root that the built-in `/workspace` mount cannot reach.
///
/// The workspace folder is already mounted at `/workspace`, but an include path
/// configured as `../shared`, or an entry file outside the workspace folder,
/// lives somewhere else. Handing the WASI process such a host path (on Windows
/// `D:\shared`) means nothing inside WASI, and the directory was never mounted —
/// so those paths never resolved at all.
export class WasiPaths {
    private readonly mounts: { kind: 'vscodeFileSystem'; uri: vscode.Uri; mountPoint: string }[] = [];
    private readonly assigned = new Map<string, string>();
    private nextMountIndex = 0;

    constructor(private readonly workspaceRoot: string) {}

    /// The mount points to hand to `createProcess`, beyond `workspaceFolder`.
    get extraMountPoints() {
        return this.mounts;
    }

    /// A source file's WASI path.
    toWasiFile(hostPath: string): string {
        const absPath = this.absolute(hostPath);
        const relative = this.relativeToWorkspace(absPath);
        if (relative !== undefined) {
            return path.posix.join('/workspace', ...posixSegments(relative));
        }
        return path.posix.join(this.mountFor(path.dirname(absPath)), path.basename(absPath));
    }

    /// A directory's WASI path, used for the include search paths.
    toWasiDirectory(hostPath: string): string {
        const absPath = this.absolute(hostPath);
        const relative = this.relativeToWorkspace(absPath);
        if (relative !== undefined) {
            return path.posix.join('/workspace', ...posixSegments(relative));
        }
        return this.mountFor(absPath);
    }

    private absolute(hostPath: string): string {
        return path.isAbsolute(hostPath) ? hostPath : path.resolve(this.workspaceRoot, hostPath);
    }

    /// The path relative to the workspace root, or `undefined` when the path is
    /// not inside the workspace and therefore cannot use the `/workspace` mount.
    private relativeToWorkspace(absPath: string): string | undefined {
        const relative = path.relative(this.workspaceRoot, absPath);
        if (relative.startsWith('..') || path.isAbsolute(relative)) {
            return undefined;
        }
        return relative;
    }

    /// A stable WASI mount point for a host directory outside the workspace.
    ///
    /// The assignment is remembered so one directory always maps to one mount
    /// point: the core dedups expanded files by path, and two mount points for
    /// the same directory would make it expand the same header twice.
    private mountFor(hostDirectory: string): string {
        const absPath = path.resolve(hostDirectory);
        const assigned = this.assigned.get(absPath);
        if (assigned !== undefined) {
            return assigned;
        }

        const mountPoint = `${EXTERNAL_MOUNT_ROOT}/${this.nextMountIndex++}`;
        this.assigned.set(absPath, mountPoint);

        // Only mount a directory that exists — `createProcess` should not be
        // handed a root that cannot be resolved. A missing directory then
        // surfaces as the core's own "file not found" error instead.
        if (fs.existsSync(absPath)) {
            this.mounts.push({
                kind: 'vscodeFileSystem',
                uri: vscode.Uri.file(absPath),
                mountPoint,
            });
        }
        return mountPoint;
    }
}

export async function expandWithProcess(
    context: vscode.ExtensionContext,
    entryPath: string,
    opts: ExpandOptions,
): Promise<string> {
    const api = await getWasm();

    const module = await getModule(api, context);

    const workspaceRoot = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? '/';
    const wasiPaths = new WasiPaths(workspaceRoot);
    const wasiEntryPath = wasiPaths.toWasiFile(entryPath);
    const wasiIncludePaths = opts.includePaths.map((p) => wasiPaths.toWasiDirectory(p));
    const extraMountPoints = wasiPaths.extraMountPoints;

    console.log('[texpand] workspaceRoot:', workspaceRoot);
    console.log('[texpand] host entryPath:', entryPath);
    console.log('[texpand] wasi entryPath:', wasiEntryPath);
    console.log('[texpand] includePaths:', wasiIncludePaths);
    console.log('[texpand] compress:', opts.compress);
    if (extraMountPoints.length > 0) {
        console.log(
            '[texpand] extra mount points:',
            extraMountPoints.map((m) => `${m.mountPoint} <- ${m.uri.fsPath}`),
        );
    }

    const proc = await api.createProcess('texpand', module, {
        env: {
            TEXPAND_ENTRY_PATH: wasiEntryPath,
            TEXPAND_COMPRESS: opts.compress ? 'true' : 'false',
            // Join on newline, not comma: a Windows include path may itself
            // contain a comma (e.g. `C:\Users\Foo,Bar\lib`), and a comma
            // delimiter would silently split it into two broken paths. Newlines
            // are effectively impossible in a legitimate path. Keep this in sync
            // with `main.rs`, which splits on `'\n'`.
            TEXPAND_INCLUDE_PATHS: wasiIncludePaths.join('\n'),
        },
        stdio: {
            out: { kind: 'pipeOut' },
            err: { kind: 'pipeOut' },
        },
        mountPoints: [
            { kind: 'workspaceFolder' },
            ...extraMountPoints,
        ],
    });

    console.log('[texpand] Process created, running...');

    let stdout = '';
    proc.stdout?.onData((data: Uint8Array) => {
        stdout += new TextDecoder().decode(data);
    });

    let stderr = '';
    proc.stderr?.onData((data: Uint8Array) => {
        stderr += new TextDecoder().decode(data);
    });

    const exitCode = await proc.run();

    console.log('[texpand] exitCode:', exitCode);
    console.log('[texpand] stdout:', stdout.substring(0, 500));
    if (stderr) {
        console.log('[texpand] stderr:', stderr.substring(0, 500));
    }

    if (exitCode !== 0) {
        throw new Error(stderr || vscode.l10n.t('Process exited with code {0}', exitCode));
    }

    const result = JSON.parse(stdout.trim());
    if (!result.success) {
        throw new Error(result.error || vscode.l10n.t('Unknown expansion error'));
    }
    return result.data;
}
