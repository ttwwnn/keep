import { describe, expect, it } from "vitest";
import { comandosParaRodar } from "./comando";

describe("comandosParaRodar", () => {
  it("lê a linha do Claude Code num bloco de código, inteira", () => {
    const m = "Rode de novo, com só esta linha:\n\n```\n! ssh -t syn@host 'sudo systemd-run --wait /bin/bash x.sh atualizar'\n```\n\nEla pede a sua senha.";
    expect(comandosParaRodar(m)).toEqual(["ssh -t syn@host 'sudo systemd-run --wait /bin/bash x.sh atualizar'"]);
  });
  it("lê a linha entre crases, num item, e a que continua na seguinte", () => {
    expect(comandosParaRodar("- `! gcloud auth login`\n\n! sudo apt \\\n  install x\n! gcloud auth login")).toEqual([
      "gcloud auth login",
      "sudo apt install x",
    ]);
  });
  it("não toma texto comum por comando", () => {
    expect(comandosParaRodar("!important\nIsto é texto! e segue\n1. **Wi-Fi:** rodar?\n```\nssh host\n```")).toEqual([]);
  });
});
