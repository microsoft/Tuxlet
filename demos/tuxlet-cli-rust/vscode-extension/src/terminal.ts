import * as vscode from "vscode";
import type { Environment, PreparedConnection } from "./tux";

export class MockSshTerminal implements vscode.Pseudoterminal {
  private readonly writeEmitter = new vscode.EventEmitter<string>();
  readonly onDidWrite = this.writeEmitter.event;

  private readonly closeEmitter = new vscode.EventEmitter<void>();
  readonly onDidClose = this.closeEmitter.event;

  private readonly prompt: string;
  private input = "";

  constructor(
    private readonly environment: Environment,
    private readonly connection: PreparedConnection
  ) {
    this.prompt = `${environment.owner.split("@")[0]}@${environment.name}:~$ `;
  }

  open(): void {
    this.writeEmitter.fire(
      [
        `Preparing SSH connection to ${this.environment.name} through Azure Bastion...`,
        `ssh -p ${this.connection.localPort} ${this.environment.owner.split("@")[0]}@${this.connection.sshHost}`,
        "",
        "Tuxlet UI mock: no Bastion tunnel, network connection, or SSH process was started.",
        'Enter "exit" to close this mock terminal.',
        "",
        this.prompt
      ].join("\r\n")
    );
  }

  close(): void {}

  handleInput(data: string): void {
    for (const character of data) {
      if (character === "\r") {
        const command = this.input.trim();
        this.input = "";
        this.writeEmitter.fire("\r\n");
        if (command === "exit") {
          this.writeEmitter.fire("Mock SSH session closed.\r\n");
          this.closeEmitter.fire();
          return;
        }
        if (command) {
          this.writeEmitter.fire(`Tuxlet mock: "${command}" was not executed.\r\n`);
        }
        this.writeEmitter.fire(this.prompt);
      } else if (character === "\u007f") {
        if (this.input) {
          this.input = this.input.slice(0, -1);
          this.writeEmitter.fire("\b \b");
        }
      } else if (character === "\u0003") {
        this.input = "";
        this.writeEmitter.fire(`^C\r\n${this.prompt}`);
      } else {
        this.input += character;
        this.writeEmitter.fire(character);
      }
    }
  }
}
