package it.fis.notespese

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat

/**
 * Legge le notifiche di Google Wallet (solo quelle: le altre app le ignora)
 * e mette i pagamenti con la carta aziendale in «Da assegnare». Cosa è un
 * pagamento e se la carta è aziendale lo decide la libreria comune.
 */
class WalletAscolto : NotificationListenerService() {
    override fun onNotificationPosted(sbn: StatusBarNotification) {
        val app = sbn.packageName ?: return
        if (app !in APP_WALLET) return
        val e = sbn.notification.extras
        val titolo = e.getCharSequence(android.app.Notification.EXTRA_TITLE)?.toString().orEmpty()
        val testo = (e.getCharSequence(android.app.Notification.EXTRA_BIG_TEXT) ?: e.getCharSequence(android.app.Notification.EXTRA_TEXT))?.toString().orEmpty()
        Nucleo.apri(this)
        val ora = java.util.Calendar.getInstance()
        val r = Nucleo.esegui("wallet_notifica", "app" to app, "titolo" to titolo, "testo" to testo,
            "data" to "%02d/%02d/%04d".format(ora.get(5), ora.get(2) + 1, ora.get(1)), "ora" to "%02d:%02d".format(ora.get(11), ora.get(12)))
        val c = Nucleo.campi(r.getOrNull() ?: return)
        if (c["registrato"] == "1") avvisa(this, c)
    }

    companion object {
        val APP_WALLET = setOf("com.google.android.apps.walletnfcrel", "com.google.android.apps.nbu.paisa.user")
        private const val CANALE = "da_assegnare"

        /** Il permesso di leggere le notifiche è dato? */
        fun permesso(c: Context) = NotificationManagerCompat.getEnabledListenerPackages(c).contains(c.packageName)

        /** Notifica di Note Spese: «Da assegnare: 23,40 GBP · Tesco». */
        fun avvisa(c: Context, p: Map<String, String>) {
            val nm = c.getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(CANALE, "Spese da assegnare", NotificationManager.IMPORTANCE_DEFAULT))
            val apri = PendingIntent.getActivity(c, 1, Intent(c, MainActivity::class.java).putExtra("da_assegnare", true)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val carta = p["carta"].orEmpty().let { if (it.isEmpty()) "" else "Pagata con la carta ••$it. " }
            val n = NotificationCompat.Builder(c, CANALE)
                .setSmallIcon(android.R.drawable.ic_menu_agenda)
                .setContentTitle("Da assegnare: ${p["importo"]} ${p["valuta"]} · ${p["esercente"]}")
                .setContentText("${carta}Tocca per metterla in una trasferta e fotografare lo scontrino.")
                .setStyle(NotificationCompat.BigTextStyle().bigText("${carta}Tocca per metterla in una trasferta e fotografare lo scontrino."))
                .setContentIntent(apri).setAutoCancel(true).build()
            runCatching { NotificationManagerCompat.from(c).notify(p["uuid"].hashCode(), n) }
        }
    }
}
