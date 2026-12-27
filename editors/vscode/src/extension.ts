// SPDX-License-Identifier: MIT OR Apache-2.0
import * as vscode from "vscode";
import {
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
} from "vscode-languageclient/node";

let client: LanguageClient | undefined;

function buildClient(): LanguageClient {
  const cfg = vscode.workspace.getConfiguration("lipos");
  const serverPath = cfg.get<string>("server.path", "lipos-lsp");
  const extraArgs = cfg.get<string[]>("server.extraArgs", []);

  const serverOptions: ServerOptions = {
    command: serverPath,
    args: ["--stdio", ...extraArgs],
  };

  const clientOptions: LanguageClientOptions = {
    documentSelector: [{ scheme: "file", language: "lipos" }],
    synchronize: {
      fileEvents: vscode.workspace.createFileSystemWatcher("**/*.lipos"),
    },
  };

  return new LanguageClient(
    "lipos-lsp",
    "Lipos Language Server",
    serverOptions,
    clientOptions
  );
}

export async function activate(
  context: vscode.ExtensionContext
): Promise<void> {
  client = buildClient();
  context.subscriptions.push(
    vscode.commands.registerCommand("lipos.restartServer", async () => {
      if (client) {
        await client.stop();
      }
      client = buildClient();
      await client.start();
    })
  );
  await client.start();
}

export async function deactivate(): Promise<void> {
  if (client) {
    await client.stop();
    client = undefined;
  }
}
