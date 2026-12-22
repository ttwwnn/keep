package br.ttwwnn.keep

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** When what the person says to the assistant is over (Fala, in Assistente.kt). */
class FalaTest {
    @Test
    fun aPausaNoMeioNaoEncerra() {
        val f = Fala()
        f.parcial("mande uma mensagem", 1_000)
        // The recognizer closes the round 700 ms later: the rest of the pause is still waited.
        assertEquals(1_800L, f.fimDaVolta("mande uma mensagem", 1_700))
        f.parcial("para o João", 3_000)
        assertNull(f.fimDaVolta("para o João", 3_000 + Fala.PAUSA))
        assertEquals("mande uma mensagem para o João", f.texto)
    }

    @Test
    fun oQueFoiOuvidoValeQuandoOReconhecedorNaoEntendeOFim() {
        val f = Fala()
        f.parcial("que horas é", 1_000)
        assertEquals(1_500L, f.fimDaVolta("", 2_000))
        assertNull(f.fimDaVolta("", 6_000))
        assertEquals("que horas é", f.texto)
    }

    @Test
    fun semNadaOuvidoTentaMaisUmaVezSo() {
        val f = Fala()
        assertEquals(0L, f.fimDaVolta("", 5_000))
        assertNull(f.fimDaVolta("", 10_000))
        assertEquals("", f.texto)
    }
}
