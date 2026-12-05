"""The GLSL prefix libghostty puts before a custom shader, read out of the library this app links.

The shader is compiled with it in front (its uniforms, then a main() calling mainImage), so this is what a cursor
effect has to compile against. Read from the binary rather than copied, so it is always the prefix of the libghostty
in vendor/, whichever that is.

usage: ghostty-prefix.py <libghostty.a>  (the prefix on stdout)
"""
import sys

data = open(sys.argv[1], "rb").read()
start = 0
while True:
    start = data.find(b"#version 430 core", start)
    if start < 0:
        sys.exit("no custom shader prefix in " + sys.argv[1])
    end = data.find(b"\0", start)
    text = data[start:end]
    if b"iCurrentCursor" in text and b"mainImage" in text:
        sys.stdout.write(text.decode())
        break
    start = end
