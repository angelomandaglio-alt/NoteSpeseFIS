package it.fis.notespese

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp

/**
 * Icone dell'app, disegnate come nel prototipo approvato (tratto 24×24):
 * sono immagini dell'app, non caratteri del font, quindi si vedono sempre.
 */
object Icone {
    private fun tratto(nome: String, spessore: Float, vararg percorsi: String, pieni: List<String> = emptyList()): ImageVector {
        val b = ImageVector.Builder(nome, 24.dp, 24.dp, 24f, 24f)
        for (d in percorsi) b.addPath(
            pathData = PathParser().parsePathString(d).toNodes(),
            fill = null, stroke = SolidColor(Color.Black), strokeLineWidth = spessore,
            strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round,
        )
        for (d in pieni) b.addPath(pathData = PathParser().parsePathString(d).toNodes(), fill = SolidColor(Color.Black))
        return b.build()
    }

    private fun cerchio(cx: Float, cy: Float, r: Float) = "M${cx - r} ${cy}a$r $r 0 1 0 ${2 * r} 0a$r $r 0 1 0 ${-2 * r} 0"

    val indietro = tratto("indietro", 2f, "M15 5l-7 7 7 7")
    val avanti = tratto("avanti", 2.2f, "M9 6l6 6-6 6")
    val menu = tratto("menu", 0f, pieni = listOf(cerchio(12f, 5f, 2f), cerchio(12f, 12f, 2f), cerchio(12f, 19f, 2f)))
    val matita = tratto("matita", 2f, "M4 20h4L19 9l-4-4L4 16z", "M13.5 6.5l4 4")
    val fotocamera = tratto("fotocamera", 1.8f, "M4 8h3l2-3h6l2 3h3v11H4z", cerchio(12f, 13f, 3.5f))
    val auto = tratto("auto", 1.8f, "M3 15v-3l2-5h11l3 5h2v3", "M5 12h14", cerchio(7.5f, 16f, 2f), cerchio(16.5f, 16f, 2f))
    val calendario = tratto("calendario", 2f, "M6 5h12a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z", "M4 10h16M9 3v4M15 3v4")
    val cestino = tratto("cestino", 2f, "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13")
    val chiudi = tratto("chiudi", 2.2f, "M6 6l12 12M18 6L6 18")
    val ricevuta = tratto("ricevuta", 2f, "M6 3h12v18l-3-2-3 2-3-2-3 2z", "M9 8h6M9 12h6")
    val spunta = tratto("spunta", 2.6f, "M5 12l5 5 9-10")
    val lucchetto = tratto("lucchetto", 2.2f, "M7 11h10a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2z", "M8 11V7a4 4 0 0 1 8 0v4")
    val ufficio = tratto("ufficio", 2f, "M4 20V9l8-5 8 5v11", "M9 20v-6h6v6", "M3 20h18")
    val email = tratto("email", 2f, "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z", "M3 7l9 6 9-6")
    val whatsapp = tratto("whatsapp", 2f, "M20 12a8 8 0 0 1-11.6 7.1L4 20l1-4.2A8 8 0 1 1 20 12z", "M9 9.5c.5 2.5 2.5 4.5 5 5l1.2-1.2")
    val carta = tratto("carta", 2f, "M5 6h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z", "M3 10h18")
}
