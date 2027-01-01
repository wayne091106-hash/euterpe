package app.euterpe.player

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import java.io.File

/** Hands a new version of this app to the system. The system accepts it only with the signature of the one that is here. */
object Renew {
  fun install(path: String) {
    val app = Playback.context ?: throw IllegalStateException("no context")
    val file = File(path)
    val installer = app.packageManager.packageInstaller
    val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
      setAppPackageName(app.packageName)
      setSize(file.length())
      // An app that updates itself need not ask again, where the system allows it.
      if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
    }
    val id = installer.createSession(params)
    installer.openSession(id).use { session ->
      session.openWrite("euterpe", 0, file.length()).use { out -> file.inputStream().use { it.copyTo(out) }; session.fsync(out) }
      val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
      session.commit(PendingIntent.getBroadcast(app, id, Intent(app, Renewed::class.java), flags).intentSender)
    }
  }
}

/** The system's answers about the package. */
class Renewed : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    when (val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
      PackageInstaller.STATUS_PENDING_USER_ACTION -> {
        @Suppress("DEPRECATION") val ask = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
        context.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
      }
      // After a finished update this runs in the new version, where the player may not be there yet.
      PackageInstaller.STATUS_SUCCESS -> Unit
      else -> if (Playback.context != null) Native.renewed("$status ${intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: ""}")
    }
  }
}
