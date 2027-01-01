package app.euterpe.player

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.provider.OpenableColumns
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Music files on this device: where they lie, and those another app hands over. */
object Files {
  val RIGHT = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_AUDIO else Manifest.permission.READ_EXTERNAL_STORAGE
  fun allowed(context: Context) = context.checkSelfPermission(RIGHT) == PackageManager.PERMISSION_GRANTED

  /** The folders the system knows music in, with how much, as text. Ring tones and recordings are left out by the system's own mark. */
  fun folders(): String {
    val app = Playback.context ?: return "{}"
    if (!allowed(app)) return JSONObject().put("allowed", false).toString()
    val count = LinkedHashMap<String, Int>()
    @Suppress("DEPRECATION") val path = MediaStore.Audio.Media.DATA
    app.contentResolver.query(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, arrayOf(path), "${MediaStore.Audio.Media.IS_MUSIC} != 0", null, null)?.use { c ->
      while (c.moveToNext()) File(c.getString(0) ?: continue).parent?.let { count[it] = (count[it] ?: 0) + 1 }
    }
    return JSONObject().put("allowed", true).put("list", JSONArray(count.map { JSONObject().put("path", it.key).put("n", it.value) })).toString()
  }

  fun hand(context: Context, intent: Intent?) {
    val uri = intent?.takeIf { it.action == Intent.ACTION_VIEW }?.data ?: return
    val app = context.applicationContext
    Thread { try { place(app, uri)?.let { Native.handed(it) } } catch (e: Exception) { Logger.warn("A file could not be opened: $e") } }.start()
  }

  /** The player reads paths. A file without one that can be read is copied, and the copy goes with the next one. */
  private fun place(app: Context, uri: Uri): String? {
    if (uri.scheme == "file") return uri.path
    @Suppress("DEPRECATION") val column = MediaStore.MediaColumns.DATA
    try { app.contentResolver.query(uri, arrayOf(column), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0)?.let { if (File(it).canRead()) return it } } } catch (_: Exception) { }
    val name = app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null } ?: "sound.mp3"
    val dir = File(app.cacheDir, "opened").apply { deleteRecursively(); mkdirs() }
    val to = File(dir, name.replace(Regex("[\\\\/:*?\"<>|]"), "_"))
    app.contentResolver.openInputStream(uri)?.use { from -> to.outputStream().use { from.copyTo(it) } } ?: return null
    return to.path
  }
}
