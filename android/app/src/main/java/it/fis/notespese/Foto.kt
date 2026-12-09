package it.fis.notespese

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.net.Uri
import androidx.core.content.FileProvider
import androidx.exifinterface.media.ExifInterface
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.tasks.await
import kotlinx.coroutines.withContext
import kotlinx.coroutines.launch
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import java.io.File

/** Una foto fatta adesso, non ancora allegata (si allega con «Salva»). */
data class FotoNuova(val file: String, val testo: String, val qr: String)

/** Foto, QR e lettura del testo degli scontrini. */
object Foto {
    private fun cartella(c: Context) = File(c.cacheDir, "foto").apply { mkdirs() }

    /** File vuoto per la fotocamera e il suo indirizzo per l'app Fotocamera. */
    fun nuovoScatto(c: Context): Pair<File, Uri> {
        val f = File(cartella(c), "scatto-${System.currentTimeMillis()}.jpg")
        return f to FileProvider.getUriForFile(c, "${c.packageName}.foto", f)
    }

    /**
     * Foto pronta da allegare: dritta (rotazione EXIF applicata) e al massimo
     * 2400 pixel sul lato lungo, JPEG. Lo scatto originale si cancella.
     */
    suspend fun prepara(c: Context, scatto: File): File = withContext(Dispatchers.IO) {
        val limiti = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(scatto.absolutePath, limiti)
        var campione = 1
        while (maxOf(limiti.outWidth, limiti.outHeight) / (campione * 2) >= 2400) campione *= 2
        val bmp = BitmapFactory.decodeFile(scatto.absolutePath, BitmapFactory.Options().apply { inSampleSize = campione })
            ?: error("foto non leggibile")
        val gradi = when (ExifInterface(scatto.absolutePath).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)) {
            ExifInterface.ORIENTATION_ROTATE_90 -> 90f
            ExifInterface.ORIENTATION_ROTATE_180 -> 180f
            ExifInterface.ORIENTATION_ROTATE_270 -> 270f
            else -> 0f
        }
        val lato = 2400f / maxOf(bmp.width, bmp.height)
        val m = Matrix().apply {
            if (lato < 1f) postScale(lato, lato)
            postRotate(gradi)
        }
        val dritta = Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, m, true)
        val pronta = File(cartella(c), "scontrino-${System.currentTimeMillis()}.jpg")
        pronta.outputStream().use { dritta.compress(Bitmap.CompressFormat.JPEG, 88, it) }
        scatto.delete()
        pronta
    }

    /** Paesi dove gli scontrini sono in cirillico. */
    private val CIRILLICO = setOf("BY", "RU", "KZ", "UA", "KG", "TJ", "UZ", "MN", "BG", "RS", "MK", "ME", "BA")

    fun cirillico(paese: String) = paese.uppercase() in CIRILLICO

    /**
     * Il lettore di Google legge il cirillico come lettere latine mescolate
     * («MuHCK», «MTOrO», «HanuyHbiMM»): tante parole con una maiuscola dopo
     * una minuscola vogliono dire che lo scontrino è in cirillico.
     */
    fun sembraCirillico(testo: String): Boolean {
        val strane = testo.split(Regex("[^\\p{L}0-9]+")).count { w ->
            w.length >= 3 && w.any { it.isLetter() } && w.zipWithNext().any { (a, b) -> a.isLowerCase() && b.isUpperCase() }
        }
        return strane >= 5 || Regex("[\\u0400-\\u04FF]").containsMatchIn(testo)
    }

    /**
     * Testo dello scontrino, letto sul telefono (vuoto se non riesce). Nei
     * paesi col cirillico prima Tesseract (russo e inglese, come sul PC), poi
     * il lettore di Google, che legge bene cifre e lettere latine.
     */
    suspend fun leggiTesto(c: Context, foto: File, paese: String = ""): String {
        val google = try {
            val img = InputImage.fromFilePath(c, Uri.fromFile(foto))
            TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS).process(img).await().text
        } catch (e: Exception) {
            ""
        }
        if (!cirillico(paese) && !sembraCirillico(google)) return google
        val tess = Tesseract.leggi(c, foto)
        return listOf(tess, google).filter { it.isNotBlank() }.joinToString("\n")
    }

    /** Inquadra un QR dal vivo: il testo, o vuoto se l'utente chiude. */
    suspend fun inquadraQr(c: Context): String = try {
        val opzioni = GmsBarcodeScannerOptions.Builder().setBarcodeFormats(Barcode.FORMAT_QR_CODE).build()
        GmsBarcodeScanning.getClient(c, opzioni).startScan().await().rawValue ?: ""
    } catch (e: Exception) {
        ""
    }

    /** Immagine ridotta per mostrarla (lato lungo al massimo `max`). */
    fun carica(percorso: String, max: Int = 1600): Bitmap? {
        val limiti = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(percorso, limiti)
        if (limiti.outWidth <= 0) return null
        var campione = 1
        while (maxOf(limiti.outWidth, limiti.outHeight) / (campione * 2) >= max) campione *= 2
        return BitmapFactory.decodeFile(percorso, BitmapFactory.Options().apply { inSampleSize = campione })
    }
}

/**
 * Scatto dello scontrino con lo **scanner di Google**: trova i bordi,
 * raddrizza la prospettiva, si correggono gli angoli e si ruota. Se lo
 * scanner non c'è (Google Play non aggiornato), fotocamera normale.
 * Ritorna la funzione che avvia lo scatto; `pronta` riceve la foto da usare.
 */
@androidx.compose.runtime.Composable
fun rememberScatto(pronta: (File) -> Unit, annullato: () -> Unit = {}): () -> Unit {
    val c = androidx.compose.ui.platform.LocalContext.current
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    var scatto by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf<File?>(null) }
    val fotocamera = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.TakePicture()) { ok ->
        val f = scatto
        if (ok && f != null) pronta(f) else annullato()
    }
    val scanner = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.StartIntentSenderForResult()) { r ->
        val uri = com.google.mlkit.vision.documentscanner.GmsDocumentScanningResult.fromActivityResultIntent(r.data)?.pages?.firstOrNull()?.imageUri
        if (r.resultCode != android.app.Activity.RESULT_OK || uri == null) { annullato(); return@rememberLauncherForActivityResult }
        scope.launch {
            val f = withContext(Dispatchers.IO) {
                val (dest, _) = Foto.nuovoScatto(c)
                c.contentResolver.openInputStream(uri)!!.use { i -> dest.outputStream().use { o -> i.copyTo(o) } }
                dest
            }
            pronta(f)
        }
    }
    return {
        val attivita = c as android.app.Activity
        val opzioni = com.google.mlkit.vision.documentscanner.GmsDocumentScannerOptions.Builder()
            .setGalleryImportAllowed(true)
            .setPageLimit(1)
            .setResultFormats(com.google.mlkit.vision.documentscanner.GmsDocumentScannerOptions.RESULT_FORMAT_JPEG)
            .setScannerMode(com.google.mlkit.vision.documentscanner.GmsDocumentScannerOptions.SCANNER_MODE_BASE_WITH_FILTER)
            .build()
        com.google.mlkit.vision.documentscanner.GmsDocumentScanning.getClient(opzioni).getStartScanIntent(attivita)
            .addOnSuccessListener { s -> scanner.launch(androidx.activity.result.IntentSenderRequest.Builder(s).build()) }
            .addOnFailureListener {
                val (f, u) = Foto.nuovoScatto(c)
                scatto = f
                fotocamera.launch(u)
            }
    }
}


/** Tesseract (cirillico): le lingue sono nell'app e si copiano una volta sola. */
object Tesseract {
    private fun cartella(c: Context): File {
        val base = File(c.filesDir, "tesseract")
        val dati = File(base, "tessdata").apply { mkdirs() }
        for (l in listOf("rus", "eng")) {
            val f = File(dati, "$l.traineddata")
            if (!f.exists() || f.length() == 0L) {
                c.assets.open("tessdata/$l.traineddata").use { i -> f.outputStream().use { o -> i.copyTo(o) } }
            }
        }
        return base
    }

    suspend fun leggi(c: Context, foto: File): String = withContext(Dispatchers.IO) {
        try {
            val bmp = BitmapFactory.decodeFile(foto.absolutePath) ?: return@withContext ""
            val api = com.googlecode.tesseract.android.TessBaseAPI()
            try {
                if (!api.init(cartella(c).absolutePath, "rus+eng")) return@withContext ""
                api.setImage(bmp)
                api.getUTF8Text() ?: ""
            } finally {
                api.recycle()
            }
        } catch (e: Throwable) {
            ""
        }
    }
}
