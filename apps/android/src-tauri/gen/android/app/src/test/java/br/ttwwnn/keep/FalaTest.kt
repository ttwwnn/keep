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

    @Test
    fun aVozDelaNaoEInterrupcaoEAPessoaSim() {
        val e = Eco()
        e.soma("Marquei a reunião com o João pra quinta, às 15 horas. Quer que eu avise a Rafaela?")
        // Its own words by the speaker, whole, cut off at the end, or some of them misheard.
        for (ouvido in listOf(
            "", "marquei", "Marquei a reunião com o João para quinta", "marquei a reunião com João para quinta as",
            "marquei a reunião com o João para quinta às 15 horas quer que eu avise a Rafa ela",
        )) assertFalse(ouvido, e.interrompeu(ouvido, 3))
        assertFalse(e.interrompeu("não", 2))
        assertTrue(e.interrompeu("espera", 3))
        assertTrue(e.interrompeu("não é sexta", 2))
        assertEquals("não é sexta", e.semEla("não é sexta"))
        // Over its own words: only the person's are sent.
        assertTrue(e.interrompeu("marquei a reunião com o João não é na sexta", 3))
        assertEquals("não é na sexta às 15 horas", e.semEla("marquei a reunião com o João não é na sexta às 15 horas"))
    }
}
