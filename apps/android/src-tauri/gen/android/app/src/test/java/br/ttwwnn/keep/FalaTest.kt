package br.ttwwnn.keep

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When what the person says to the assistant is over (Fala and Volume, in Assistente.kt). */
class FalaTest {
    @Test
    fun aPausaNoMeioNaoEncerra() {
        val f = Fala(0)
        f.parcial("mande uma mensagem", 1_000)
        // The recognizer closes the segment at once: the rest of the pause is still waited.
        f.fimDoTrecho("mande uma mensagem", 1_700)
        assertEquals(1_000 + Fala.PAUSA, f.prazo())
        f.parcial("para o João", 3_000)
        assertEquals(3_000 + Fala.PAUSA, f.prazo())
        f.fimDoTrecho("", 3_500)
        assertEquals("mande uma mensagem para o João", f.texto)
    }

    @Test
    fun aVozSemPalavraNovaSeguraAFalaMasNaoParaSempre() {
        val f = Fala(0)
        f.parcial("que horas", 1_000)
        f.voz(3_500)
        assertEquals(3_500 + Fala.PAUSA, f.prazo())
        f.voz(60_000)
        assertEquals(1_000 + Fala.PAUSA + Fala.TOLERANCIA, f.prazo())
    }

    @Test
    fun semPalavraNenhumaEsperaAPrimeiraEAFalaLongaTemLimite() {
        val f = Fala(500)
        f.fimDoTrecho("", 5_000)
        assertEquals(500 + Fala.ESPERA, f.prazo())
        assertEquals("", f.texto)
        f.parcial("oi", 299_900)
        assertEquals(500 + Fala.LIMITE, f.prazo())
        assertEquals(500 + Fala.ESPERA_SEGUINDO, Fala(500, Fala.ESPERA_SEGUINDO).prazo())
    }

    @Test
    fun aVozSeDistingueDoRuidoDoLugar() {
        val v = Volume()
        fun som(altura: Int) = ShortArray(1_600) { (if (it % 2 == 0) altura else -altura).toShort() }
        repeat(20) { assertFalse(v.temVoz(som(200), 1_600)) }
        assertTrue(v.temVoz(som(2_000), 1_600))
        // A louder place becomes the quiet of now.
        repeat(600) { v.temVoz(som(1_000), 1_600) }
        assertFalse(v.temVoz(som(1_000), 1_600))
        assertTrue(v.temVoz(som(6_000), 1_600))
    }
}
