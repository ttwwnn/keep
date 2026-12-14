package br.ttwwnn.keep

import java.net.Inet4Address
import java.net.InetAddress

/**
 * The control of this phone by a paired computer (docs/android.md, "Controle pelo computador"), in what of it is plain
 * rules, without Android (ControleServico.kt does the rest): when the channel may be open, which addresses are the
 * tailnet's, and what the proof of a request is made over. The computer's side is crates/keep/src/celular.rs, and the
 * proof's test vector is the same in both.
 */
object Controle {
    /** The channel's port, at the phone's Tailscale address and nowhere else. */
    const val PORTA = 27185

    /** What every proof starts with: the protocol and its version. */
    private const val ROTULO = "keep-controle/1"

    /** What the proof of a request is made over: the protocol, this connection's challenge and the very request, a
     *  line each. */
    fun mensagem(desafio: String, pedido: String): ByteArray = "$ROTULO\n$desafio\n$pedido".toByteArray(Charsets.UTF_8)

    /** One of Tailscale's addresses (100.64.0.0/10): the channel listens on the phone's, and answers only these. */
    fun daTailscale(endereco: InetAddress): Boolean {
        if (endereco !is Inet4Address) return false
        val b = endereco.address
        return (b[0].toInt() and 0xff) == 100 && (b[1].toInt() and 0xff) in 64..127
    }

    /** The name of a Wi-Fi as Android gives it (between quotes when it is text): null when Android did not tell it
     *  (`<unknown ssid>`, without the location's permission or with the location off), or gave it in hex. */
    fun nomeDoWifi(ssid: String?): String? {
        if (ssid == null || ssid.length < 3 || !ssid.startsWith('"') || !ssid.endsWith('"')) return null
        return ssid.substring(1, ssid.length - 1).takeIf { it.isNotEmpty() }
    }

    /**
     * Why the channel stays closed on the networks the phone is on, or null when it may open: on mobile data (no
     * Wi-Fi), or on Wi-Fi networks all among the person's private ones. `wifis` are the names of the Wi-Fi networks the
     * phone is connected to, null for one whose name Android did not tell: for all the phone knows, a public one.
     */
    fun fechadoPelaRede(wifis: List<String?>, privados: Set<String>): String? {
        for (w in wifis) {
            if (w == null) return "o nome do Wi-Fi não se leu (a localização do celular está desligada, ou o Keep sem ela)"
            if (w !in privados) return "o Wi-Fi “$w” não está entre os privados"
        }
        return null
    }
}
