#!/usr/bin/env python3
"""Um servidor SMTP de mentira, só em 127.0.0.1, para os testes do `keep ia email` (docs/ia.md, "E-mail para a IA").
Nenhum teste manda nada a terceiros: o núcleo conversa com este servidor, que guarda o que recebeu numa pasta.

  smtp-falso.py certs PASTA
      cria em PASTA uma autoridade de teste (ca.pem), o certificado do servidor para localhost e 127.0.0.1 assinado
      por ela (servidor.pem e servidor.key) e um que se assina sozinho, que nenhum cliente deve aceitar (intruso.pem e
      intruso.key), com o `openssl` da máquina

  smtp-falso.py servir PASTA [--modo starttls|tls|sem-tls] [--intruso] [--recusar ENDEREÇO]… [--senha SENHA] [--mudo]
      atende numa porta livre de 127.0.0.1, que escreve em PASTA/porta
      starttls  oferece STARTTLS e só aceita AUTH depois dele (o padrão)
      tls       TLS desde o primeiro byte (a porta 465)
      sem-tls   não oferece STARTTLS e aceita AUTH sem criptografia: o servidor rebaixado que o cliente deve recusar
      --intruso    apresenta o certificado que se assina sozinho
      --recusar    RCPT TO desse endereço recebe 550
      --senha      só essa senha entra; outra recebe 535 com a senha errada repetida no texto, para o teste ver a máscara
      --mudo       aceita a conexão e nunca responde
  Cada comando recebido vira uma linha de PASTA/comandos.log (o AUTH sem a senha, com "tls=sim|nao"); cada mensagem
  aceita, PASTA/msg-N.json: {"usuario", "senha", "de", "para", "dados", "tls"}.
"""

import base64
import json
import os
import socketserver
import ssl
import subprocess
import sys
import threading
import time


def certs(pasta):
    os.makedirs(pasta, exist_ok=True)

    def roda(*args):
        subprocess.run(["openssl", *args], cwd=pasta, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    roda("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "ca.key", "-out", "ca.pem", "-days", "30",
         "-subj", "/CN=Keep teste CA", "-addext", "basicConstraints=critical,CA:TRUE",
         "-addext", "keyUsage=critical,keyCertSign,cRLSign")
    roda("req", "-newkey", "rsa:2048", "-nodes", "-keyout", "servidor.key", "-out", "servidor.csr",
         "-subj", "/CN=localhost")
    with open(os.path.join(pasta, "servidor.ext"), "w") as f:
        f.write("subjectAltName=DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\n"
                "basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\n")
    roda("x509", "-req", "-in", "servidor.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial",
         "-out", "servidor.pem", "-days", "30", "-sha256", "-extfile", "servidor.ext")
    roda("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "intruso.key", "-out", "intruso.pem",
         "-days", "30", "-subj", "/CN=localhost", "-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1")


class Servidor(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def handle_error(self, request, client_address):
        # O cliente que desiste no meio do TLS (o certificado de outro, o servidor sem STARTTLS) é o esperado.
        pass


def servir(pasta, argv):
    modo, intruso, recusar, senha, mudo = "starttls", False, set(), None, False
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--modo":
            modo = argv[i + 1]; i += 2
        elif a == "--intruso":
            intruso = True; i += 1
        elif a == "--recusar":
            recusar.add(argv[i + 1].lower()); i += 2
        elif a == "--senha":
            senha = argv[i + 1]; i += 2
        elif a == "--mudo":
            mudo = True; i += 1
        else:
            sys.exit(f"opção desconhecida: {a}")
    nome = "intruso" if intruso else "servidor"
    contexto = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    contexto.load_cert_chain(os.path.join(pasta, nome + ".pem"), os.path.join(pasta, nome + ".key"))
    trava = threading.Lock()
    contagem = [0]

    def anota(linha):
        with trava, open(os.path.join(pasta, "comandos.log"), "a") as f:
            f.write(linha + "\n")

    class Sessao(socketserver.StreamRequestHandler):
        def handle(self):
            if mudo:
                time.sleep(120)
                return
            self.tls = False
            if modo == "tls":
                self.cifra()
            self.usuario = self.senha = self.de = None
            self.para = []
            self.diz("220 falso.local ESMTP de teste")
            while True:
                linha = self.rfile.readline(65537)
                if not linha:
                    return
                texto = linha.decode("utf-8", "replace").rstrip("\r\n")
                verbo = texto.split(" ", 1)[0].upper()
                anota(("AUTH " + texto.split(" ")[1] if verbo == "AUTH" and " " in texto else texto)
                      + (f" tls={'sim' if self.tls else 'nao'}" if verbo == "AUTH" else ""))
                if verbo in ("EHLO", "HELO"):
                    oferta = ["falso.local"]
                    if modo == "starttls" and not self.tls:
                        oferta.append("STARTTLS")
                    oferta += ["AUTH PLAIN LOGIN", "8BITMIME"]
                    self.diz("\r\n".join(("250 " if n == len(oferta) - 1 else "250-") + o for n, o in enumerate(oferta)))
                elif verbo == "STARTTLS" and modo == "starttls" and not self.tls:
                    self.diz("220 2.0.0 pronto")
                    self.cifra()
                elif verbo == "AUTH":
                    self.autentica(texto.split(" ")[1:])
                elif verbo == "MAIL":
                    if self.usuario is None:
                        self.diz("530 5.7.0 autentique-se antes")
                        continue
                    self.de, self.para = texto.split(":", 1)[1].strip().strip("<>").split(">")[0], []
                    self.diz("250 2.1.0 ok")
                elif verbo == "RCPT":
                    quem = texto.split(":", 1)[1].strip().split(">")[0].strip("<")
                    if quem.lower() in recusar:
                        self.diz(f"550 5.1.1 <{quem}>: caixa que não existe")
                    else:
                        self.para.append(quem)
                        self.diz("250 2.1.5 ok")
                elif verbo == "DATA":
                    self.diz("354 manda")
                    partes = []
                    while True:
                        l = self.rfile.readline(1 << 20)
                        if not l or l == b".\r\n":
                            break
                        partes.append(l[1:] if l.startswith(b"..") else l)
                    with trava:
                        contagem[0] += 1
                        n = contagem[0]
                    with open(os.path.join(pasta, f"msg-{n}.json"), "w") as f:
                        json.dump({"usuario": self.usuario, "senha": self.senha, "de": self.de, "para": self.para,
                                   "dados": b"".join(partes).decode("utf-8", "replace"), "tls": self.tls}, f)
                    self.diz(f"250 2.0.0 OK falso-{n}")
                elif verbo == "RSET":
                    self.de, self.para = None, []
                    self.diz("250 2.0.0 ok")
                elif verbo == "NOOP":
                    self.diz("250 2.0.0 ok")
                elif verbo == "QUIT":
                    self.diz("221 2.0.0 tchau")
                    return
                else:
                    self.diz("502 5.5.2 não sei")

        def diz(self, texto):
            self.wfile.write((texto + "\r\n").encode())
            self.wfile.flush()

        def cifra(self):
            self.request = contexto.wrap_socket(self.request, server_side=True)
            self.rfile = self.request.makefile("rb")
            self.wfile = self.request.makefile("wb")
            self.tls = True

        def autentica(self, partes):
            mecanismo = partes[0].upper() if partes else ""
            if mecanismo == "PLAIN":
                dado = partes[1] if len(partes) > 1 else self.pergunta("")
                campos = base64.b64decode(dado).split(b"\0")
                usuario, segredo = campos[-2].decode(), campos[-1].decode()
            elif mecanismo == "LOGIN":
                usuario = base64.b64decode(self.pergunta("VXNlcm5hbWU6")).decode()
                segredo = base64.b64decode(self.pergunta("UGFzc3dvcmQ6")).decode()
            else:
                self.diz("504 5.5.4 mecanismo desconhecido")
                return
            if senha is not None and segredo != senha:
                self.diz(f"535 5.7.8 usuário ou senha errados ({segredo})")
                return
            self.usuario, self.senha = usuario, segredo
            self.diz("235 2.7.0 entrou")

        def pergunta(self, desafio):
            self.diz("334 " + desafio)
            return self.rfile.readline(65537).decode().strip()

    servidor = Servidor(("127.0.0.1", 0), Sessao)
    porta = os.path.join(pasta, "porta")
    with open(porta + ".tmp", "w") as f:
        f.write(str(servidor.server_address[1]))
    os.replace(porta + ".tmp", porta)
    servidor.serve_forever()


if __name__ == "__main__":
    if len(sys.argv) >= 3 and sys.argv[1] == "certs":
        certs(sys.argv[2])
    elif len(sys.argv) >= 3 and sys.argv[1] == "servir":
        servir(sys.argv[2], sys.argv[3:])
    else:
        sys.exit(__doc__)
