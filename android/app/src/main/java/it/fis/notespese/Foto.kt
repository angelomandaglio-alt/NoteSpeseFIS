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

    /** Testo dello scontrino, letto sul telefono (vuoto se non riesce). */
    suspend fun leggiTesto(c: Context, foto: File): String = try {
        val img = InputImage.fromFilePath(c, Uri.fromFile(foto))
        TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS).process(img).await().text
    } catch (e: Exception) {
        ""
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
