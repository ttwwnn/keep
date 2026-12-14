import { expect, test } from "vitest";
import type { Computador, Controle } from "./api";
import { faltas, situacao } from "./controle";

const computador: Computador = {
  id: "SHA256:mac", nome: "Mac", nome_de_la: null, usuario: "ana", enderecos: ["100.64.0.1"], porta: 22,
  impressao: "SHA256:mac", senha: false,
};

const pronto: Controle = {
  disponivel: true, ligado: true, aberto: true, rede: "dados móveis", endereco: "100.64.0.2", chave: true,
  computador: "SHA256:mac", nomeDoComputador: "Mac", privados: [], emWifi: false, localizacao: true,
  localizacaoLigada: true, avisos: true, tailscale: "100.64.0.2",
};

test("com tudo feito, nada falta, e a linha diz quem controla e por qual rede", () => {
  expect(faltas(pronto, [computador])).toEqual([]);
  expect(situacao(pronto)).toBe("Aberto: Mac pode ler a tela e tocar neste celular, pela Tailscale (dados móveis).");
});

test("desligado, falta a Acessibilidade, que a pessoa liga nos ajustes do Android, por último", () => {
  const c = { ...pronto, ligado: false, aberto: false, chave: false, avisos: false };
  expect(faltas(c, [computador])).toEqual(["computador", "avisos", "acessibilidade"]);
  expect(situacao(c)).toBe("Desligado: nenhum computador alcança este celular.");
});

test("a chave com um computador que não está mais pareado pede outro", () => {
  expect(faltas({ ...pronto, computador: "SHA256:outro" }, [computador])).toEqual(["computador"]);
});

test("ligado e fechado, a linha diz por quê, e a localização vem antes de ligá-la no celular", () => {
  const c = { ...pronto, aberto: false, emWifi: true, localizacao: false, motivo: "o nome do Wi-Fi não se leu" };
  expect(faltas(c, [computador])).toEqual(["localizacao"]);
  expect(faltas({ ...c, localizacao: true, localizacaoLigada: false }, [computador])).toEqual(["localizacaoLigada"]);
  expect(situacao(c)).toBe("Ligado, mas fechado agora: o nome do Wi-Fi não se leu.");
});

test("antes do Android 11, o controle não existe e não pede nada", () => {
  const c = { ...pronto, disponivel: false, ligado: false, aberto: false };
  expect(faltas(c, [computador])).toEqual([]);
  expect(situacao(c)).toBe("O controle precisa do Android 11 ou mais novo.");
});
