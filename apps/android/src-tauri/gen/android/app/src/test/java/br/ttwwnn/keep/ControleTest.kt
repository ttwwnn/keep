package br.ttwwnn.keep

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetAddress
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/** The plain rules of the control by a computer (Controle.kt), on the computer's JVM. */
class ControleTest {
    /** The same vector as the computer's side (crates/keep/src/celular.rs, `a_prova_e_a_mesma_do_celular`). */
    @Test
    fun aProvaEAMesmaDoComputador() {
        val chave = ByteArray(32) { it.toByte() }
        val mac = Mac.getInstance("HmacSHA256").apply { init(SecretKeySpec(chave, "HmacSHA256")) }
        val prova = mac.doFinal(Controle.mensagem("AAECAw==", """{"acao":"tela"}"""))
        assertEquals(
            "afd7f947a70f95379931cd9259e1d0fdf86467819faa3647b39c57a9e395ec1b",
            prova.joinToString("") { "%02x".format(it) },
        )
    }

    @Test
    fun soOsEnderecosDaTailscale() {
        assertTrue(Controle.daTailscale(InetAddress.getByName("100.64.0.1")))
        assertTrue(Controle.daTailscale(InetAddress.getByName("100.127.255.254")))
        assertFalse(Controle.daTailscale(InetAddress.getByName("100.63.255.255")))
        assertFalse(Controle.daTailscale(InetAddress.getByName("100.128.0.1")))
        assertFalse(Controle.daTailscale(InetAddress.getByName("192.168.0.10")))
        assertFalse(Controle.daTailscale(InetAddress.getByName("127.0.0.1")))
        assertFalse(Controle.daTailscale(InetAddress.getByName("fd7a:115c:a1e0::1")))
    }

    @Test
    fun oNomeDoWifiSoQuandoOAndroidDiz() {
        assertEquals("Casa", Controle.nomeDoWifi("\"Casa\""))
        assertNull(Controle.nomeDoWifi("<unknown ssid>"))
        assertNull(Controle.nomeDoWifi(null))
        assertNull(Controle.nomeDoWifi("\"\""))
        assertNull(Controle.nomeDoWifi("436173610a"))
    }

    @Test
    fun abreSoNosDadosMoveisENosWifiPrivados() {
        val privados = setOf("Casa")
        assertNull(Controle.fechadoPelaRede(emptyList(), privados))
        assertNull(Controle.fechadoPelaRede(listOf("Casa"), privados))
        assertTrue(Controle.fechadoPelaRede(listOf("Café"), privados)!!.contains("Café"))
        assertNotNull(Controle.fechadoPelaRede(listOf(null), privados))
        assertNotNull(Controle.fechadoPelaRede(listOf("Casa", "Café"), privados))
        assertNotNull(Controle.fechadoPelaRede(listOf("Casa"), emptySet()))
    }
}
