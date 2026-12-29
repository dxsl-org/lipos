// SPDX-License-Identifier: MIT OR Apache-2.0
import * as cp from "child_process";
import * as crypto from "crypto";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import {
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
} from "vscode-languageclient/node";

let client: LanguageClient | undefined;
let fileWatcher: vscode.FileSystemWatcher | undefined;
let serverOpQueue: Promise<void> = Promise.resolve();

let previewPanel: vscode.WebviewPanel | undefined;
let previewFile: string | undefined;
let previewDesign = "fluent";
let previewDark = false;
let previewSeq = 0;
let activePreviewProc: cp.ChildProcess | undefined;

const resolvedToolCache = new Map<string, string>();
const DESIGNS = ["fluent", "material", "cupertino", "cellos", "classic", "paper"];

function enqueueServerOp(op: () => Promise<void>): Promise<void> {
  const next = serverOpQueue.then(op, op);
  serverOpQueue = next.catch(() => {
    // Keep the queue alive even if an operation rejects.
  });
  return next;
}

async function fileIsAccessible(filePath: string): Promise<boolean> {
  try {
    const mode = process.platform === "win32" ? fs.constants.F_OK : fs.constants.X_OK;
    await fs.promises.access(filePath, mode);
    return true;
  } catch {
    return false;
  }
}

async function fileExists(filePath: string): Promise<boolean> {
  try {
    await fs.promises.access(filePath, fs.constants.F_OK);
    return true;
  } catch {
    return false;
  }
}

async function binaryExists(cmd: string): Promise<boolean> {
  if (!cmd) {
    return false;
  }
  if (path.isAbsolute(cmd) || cmd.includes(path.sep) || (process.platform === "win32" && cmd.includes("/"))) {
    return fileIsAccessible(cmd);
  }
  const finder = process.platform === "win32" ? "where" : "which";
  return new Promise((resolve) => {
    cp.execFile(finder, [cmd], { timeout: 5000 }, (err) => {
      resolve(!err);
    });
  });
}

async function resolveToolPath(
  configured: string,
  defaultBase: string,
  context?: vscode.ExtensionContext
): Promise<string | null> {
  const cacheKey = `${defaultBase}\0${configured}`;
  const cached = resolvedToolCache.get(cacheKey);
  if (cached !== undefined) {
    return cached;
  }

  if (await binaryExists(configured)) {
    resolvedToolCache.set(cacheKey, configured);
    return configured;
  }
  const exe = process.platform === "win32" ? `${defaultBase}.exe` : defaultBase;
  const cargoBin = path.join(os.homedir(), ".cargo", "bin", exe);
  if (await fileIsAccessible(cargoBin)) {
    resolvedToolCache.set(cacheKey, cargoBin);
    return cargoBin;
  }
  if (context) {
    const bundled = path.join(context.globalStorageUri.fsPath, "bin", exe);
    if (await fileIsAccessible(bundled)) {
      resolvedToolCache.set(cacheKey, bundled);
      return bundled;
    }
  }
  return null;
}

function buildClient(serverPath: string): {
  client: LanguageClient;
  watcher: vscode.FileSystemWatcher;
} {
  const cfg = vscode.workspace.getConfiguration("lipos");
  const extraArgs = cfg.get<string[]>("server.extraArgs", []);
  const watcher = vscode.workspace.createFileSystemWatcher("**/*.lipos");

  const serverOptions: ServerOptions = {
    command: serverPath,
    args: ["--stdio", ...extraArgs],
  };

  const clientOptions: LanguageClientOptions = {
    documentSelector: [{ scheme: "file", language: "lipos" }],
    synchronize: {
      fileEvents: watcher,
    },
  };

  return {
    client: new LanguageClient(
      "lipos-lsp",
      "Lipos Language Server",
      serverOptions,
      clientOptions
    ),
    watcher,
  };
}

async function stopServerUnlocked(): Promise<void> {
  if (client) {
    const activeClient = client;
    client = undefined;
    try {
      await activeClient.stop();
    } catch {
      // Ignore stop errors during restart/shutdown.
    }
  }
  if (fileWatcher) {
    fileWatcher.dispose();
    fileWatcher = undefined;
  }
}

async function promptMissingServer(): Promise<void> {
  const choice = await vscode.window.showWarningMessage(
    "`lipos-lsp` was not found on PATH. Install it to enable diagnostics, completion, formatting, and navigation.",
    "Install with Cargo",
    "Open Releases"
  );
  if (choice === "Install with Cargo") {
    const term = vscode.window.createTerminal("Install lipos-lsp");
    term.show();
    term.sendText("cargo install lipos-lsp");
  } else if (choice === "Open Releases") {
    await vscode.env.openExternal(
      vscode.Uri.parse("https://github.com/dxsl-org/lipos/releases/latest")
    );
  }
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function renderPreviewHtml(imgDataUri: string | null, errorMsg: string | null): string {
  const nonce = crypto.randomBytes(16).toString("base64");
  const buttons = DESIGNS.map(
    (d) =>
      `<button type="button" class="${d === previewDesign ? "active" : ""}" data-design="${d}">${d}</button>`
  ).join("");
  const body = errorMsg
    ? `<pre class="err">${escapeHtml(errorMsg)}</pre>`
    : `<img src="${imgDataUri ?? ""}" alt="Lipos live preview" />`;
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'nonce-${nonce}';" />
<style>
  body { font-family: system-ui, sans-serif; margin: 0; padding: 12px; background: var(--vscode-editor-background); color: var(--vscode-editor-foreground); }
  .bar { display: flex; gap: 6px; flex-wrap: wrap; align-items: center; margin-bottom: 12px; }
  button { border: 1px solid var(--vscode-button-border, #555); background: transparent; color: inherit; padding: 4px 10px; border-radius: 4px; cursor: pointer; }
  button.active { background: var(--vscode-button-background); color: var(--vscode-button-foreground); }
  img { max-width: 100%; border: 1px solid var(--vscode-panel-border, #444); border-radius: 6px; display: block; }
  .err { color: var(--vscode-errorForeground); white-space: pre-wrap; padding: 12px; border: 1px solid var(--vscode-errorForeground); border-radius: 6px; }
</style>
</head>
<body>
  <div class="bar">
    ${buttons}
    <button type="button" id="toggle-dark" class="${previewDark ? "active" : ""}">${previewDark ? "Dark" : "Light"}</button>
  </div>
  ${body}
  <script nonce="${nonce}">
    const vscode = acquireVsCodeApi();
    for (const btn of document.querySelectorAll("button[data-design]")) {
      btn.addEventListener("click", () => {
        vscode.postMessage({ type: "design", design: btn.getAttribute("data-design") });
      });
    }
    const darkBtn = document.getElementById("toggle-dark");
    if (darkBtn) {
      darkBtn.addEventListener("click", () => {
        vscode.postMessage({ type: "toggleDark" });
      });
    }
  </script>
</body>
</html>`;
}

function killActivePreviewProcess(): void {
  if (activePreviewProc) {
    const proc = activePreviewProc;
    activePreviewProc = undefined;
    try {
      proc.kill();
    } catch {
      // Ignore if the process has already exited.
    }
  }
}

function execPreviewCli(
  cliPath: string,
  args: string[]
): Promise<{ ok: boolean; output: string }> {
  killActivePreviewProcess();
  return new Promise((resolve) => {
    const proc = cp.execFile(
      cliPath,
      args,
      { encoding: "utf8", timeout: 15000 },
      (err, stdout, stderr) => {
        if (activePreviewProc === proc) {
          activePreviewProc = undefined;
        }
        if (err) {
          const msg = (stderr || stdout || err.message || "").trim();
          resolve({ ok: false, output: msg });
          return;
        }
        resolve({ ok: true, output: (stderr || stdout || "").trim() });
      }
    );
    activePreviewProc = proc;
  });
}

async function refreshPreview(context: vscode.ExtensionContext): Promise<void> {
  if (!previewPanel || !previewFile || !vscode.workspace.isTrusted) {
    return;
  }
  const seq = ++previewSeq;
  killActivePreviewProcess();

  const targetFile = previewFile;
  const design = previewDesign;
  const dark = previewDark;

  const cfg = vscode.workspace.getConfiguration("lipos");
  const configuredCli = cfg.get<string>("cli.path", "cargo-lipos");
  const cliPath = await resolveToolPath(configuredCli, "cargo-lipos", context);
  if (seq !== previewSeq || !previewPanel) {
    return;
  }
  if (!cliPath) {
    previewPanel.webview.html = renderPreviewHtml(
      null,
      `Failed to locate \`${configuredCli}\`. Install with \`cargo install cargo-lipos\`.`
    );
    return;
  }

  let tmpDir: string | undefined;
  try {
    tmpDir = await fs.promises.mkdtemp(path.join(os.tmpdir(), "lipos-preview-"));
    const outPng = path.join(tmpDir, "preview.png");
    const args = [
      "preview",
      targetFile,
      "--design",
      design,
      "--size",
      "720x520",
      "--png",
      outPng,
    ];
    if (dark) {
      args.push("--dark");
    }
    const res = await execPreviewCli(cliPath, args);
    if (seq !== previewSeq || !previewPanel) {
      return;
    }
    if (!res.ok || !(await fileExists(outPng))) {
      const err =
        res.output ||
        `Failed to run \`${cliPath}\`. Install with \`cargo install cargo-lipos\`.`;
      previewPanel.webview.html = renderPreviewHtml(null, err);
      return;
    }
    const data = await fs.promises.readFile(outPng);
    if (seq !== previewSeq || !previewPanel) {
      return;
    }
    previewPanel.webview.html = renderPreviewHtml(
      `data:image/png;base64,${data.toString("base64")}`,
      null
    );
  } catch (err) {
    if (seq === previewSeq && previewPanel) {
      const msg = err instanceof Error ? err.message : String(err);
      previewPanel.webview.html = renderPreviewHtml(null, msg);
    }
  } finally {
    if (tmpDir) {
      await fs.promises.rm(tmpDir, { recursive: true, force: true }).catch(() => {
        // Ignore temp cleanup failure.
      });
    }
  }
}

export async function activate(
  context: vscode.ExtensionContext
): Promise<void> {
  const startServerUnlocked = async (): Promise<void> => {
    if (!vscode.workspace.isTrusted) {
      return;
    }
    await stopServerUnlocked();

    const cfg = vscode.workspace.getConfiguration("lipos");
    const configured = cfg.get<string>("server.path", "lipos-lsp");
    const serverPath = await resolveToolPath(configured, "lipos-lsp", context);
    if (!serverPath) {
      void promptMissingServer();
      return;
    }
    const built = buildClient(serverPath);
    client = built.client;
    fileWatcher = built.watcher;
    try {
      await client.start();
    } catch (err) {
      await stopServerUnlocked();
      throw err;
    }
  };

  const startServer = (): Promise<void> => enqueueServerOp(startServerUnlocked);

  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration("lipos")) {
        resolvedToolCache.clear();
      }
    }),
    vscode.workspace.onDidGrantWorkspaceTrust(() => {
      void startServer();
    }),
    vscode.commands.registerCommand("lipos.restartServer", async () => {
      if (!vscode.workspace.isTrusted) {
        void vscode.window.showWarningMessage(
          "Lipos language server is disabled in untrusted workspaces. Trust this workspace to start `lipos-lsp`."
        );
        return;
      }
      resolvedToolCache.clear();
      await enqueueServerOp(async () => {
        await stopServerUnlocked();
        await startServerUnlocked();
      });
    }),
    vscode.commands.registerCommand("lipos.openPreview", async () => {
      if (!vscode.workspace.isTrusted) {
        void vscode.window.showWarningMessage(
          "Lipos live preview is disabled in untrusted workspaces. Trust this workspace to run `cargo-lipos`."
        );
        return;
      }
      const editor = vscode.window.activeTextEditor;
      if (!editor || editor.document.languageId !== "lipos") {
        void vscode.window.showInformationMessage("Open a `.lipos` file to preview it.");
        return;
      }
      if (editor.document.isUntitled || editor.document.uri.scheme !== "file") {
        void vscode.window.showInformationMessage(
          "Save this `.lipos` file to disk before opening Live Preview."
        );
        return;
      }
      if (editor.document.isDirty) {
        const saved = await editor.document.save();
        if (!saved) {
          void vscode.window.showInformationMessage(
            `Previewing last saved version of ${path.basename(editor.document.fileName)}.`
          );
        }
      }
      previewFile = editor.document.fileName;
      if (!previewPanel) {
        previewPanel = vscode.window.createWebviewPanel(
          "liposPreview",
          `Preview: ${path.basename(previewFile)}`,
          vscode.ViewColumn.Beside,
          { enableScripts: true }
        );
        previewPanel.onDidDispose(() => {
          killActivePreviewProcess();
          previewPanel = undefined;
          previewSeq += 1;
        });
        previewPanel.webview.onDidReceiveMessage((msg: { type?: string; design?: string }) => {
          if (msg.type === "design" && msg.design && DESIGNS.includes(msg.design)) {
            previewDesign = msg.design;
            void refreshPreview(context);
          } else if (msg.type === "toggleDark") {
            previewDark = !previewDark;
            void refreshPreview(context);
          }
        });
      } else {
        previewPanel.title = `Preview: ${path.basename(previewFile)}`;
        previewPanel.reveal(vscode.ViewColumn.Beside);
      }
      void refreshPreview(context);
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (previewPanel && previewFile && doc.languageId === "lipos") {
        void refreshPreview(context);
      }
    })
  );

  await startServer();
}

export async function deactivate(): Promise<void> {
  killActivePreviewProcess();
  previewSeq += 1;
  if (previewPanel) {
    previewPanel.dispose();
    previewPanel = undefined;
  }
  await enqueueServerOp(stopServerUnlocked);
}
