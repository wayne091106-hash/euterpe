package app.euterpe.player

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import androidx.annotation.Keep
import androidx.core.content.ContextCompat

/** The two directions between the player, which lives in Rust, and the system. */
@Keep
object Native {
  @JvmStatic external fun ready()
  @JvmStatic external fun act(what: String, at: Long)

  /** What came of the windows opened by `choose`: an account, or why there is none. */
  @JvmStatic external fun chosen(who: String, error: String)

  /** Whether the music goes on without a window. */
  @JvmStatic external fun stays(): Boolean

  /** A sound file handed over by another app. */
  @JvmStatic external fun handed(path: String)

  /** Why a new version did not go in, or nothing when it did. */
  @JvmStatic external fun renewed(error: String)

  @JvmStatic fun sounds() = Files.folders()
  @JvmStatic fun install(path: String) = Renew.install(path)
  @JvmStatic fun google() = Google.works()
  @JvmStatic fun choose() = Google.choose()
  @JvmStatic fun token(who: String, old: String) = Google.token(who, old)

  /** Called from a Rust thread. `mode` is 0 for nothing, 1 for paused, 2 for playing, 3 for the official player. */
  @JvmStatic
  fun show(id: String, title: String, by: String, album: String, duration: Long, at: Long, speed: Float, mode: Int, liked: Boolean) =
    Playback.post { show(Playback.Now(id, title, by, album, duration, at, speed, mode, liked)) }

  @JvmStatic
  fun art(id: String, bytes: ByteArray) {
    val picture = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return
    Playback.post { art(id, picture) }
  }

  @JvmStatic
  fun open(url: String) = Playback.post { browse(url) }
}

/** Keeps the music alive while the window is away, and speaks for it on the lock screen and to headsets. */
object Playback {
  data class Now(val id: String, val title: String, val by: String, val album: String, val duration: Long, val at: Long, val speed: Float, val mode: Int, val liked: Boolean)

  const val NOTE = 1
  private const val CHANNEL = "playback"
  private val main = Handler(Looper.getMainLooper())
  private lateinit var app: Context
  private lateinit var session: MediaSession
  private lateinit var focus: AudioFocusRequest
  private lateinit var awake: PowerManager.WakeLock
  private val audio get() = app.getSystemService(AudioManager::class.java)
  private val notes get() = app.getSystemService(NotificationManager::class.java)
  private var now: Now? = null
  private var picture: Pair<String, Bitmap>? = null
  private var held = false
  /** Music was playing when something else took the sound for a moment, and goes on afterwards. */
  private var resume = false
  /** A press asked for music that has not started yet. */
  private var wish = false
  private val late = Runnable { wish = false; check() }
  private val enough = Runnable { drop(); check() }
  internal var service: PlaybackService? = null

  internal val context get() = if (::app.isInitialized) app else null
  fun post(what: Playback.() -> Unit) { main.post { if (::app.isInitialized) what() } }

  fun begin(context: Context) {
    if (::app.isInitialized) return
    app = context.applicationContext
    notes.createNotificationChannel(NotificationChannel(CHANNEL, app.getString(R.string.playback), NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) })
    awake = app.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "euterpe:playback").apply { setReferenceCounted(false) }
    session = MediaSession(app, "Euterpe").apply {
      setSessionActivity(open())
      setCallback(object : MediaSession.Callback() {
        override fun onPlay() = play()
        override fun onPause() = pause()
        override fun onStop() = pause()
        override fun onSkipToNext() = play("next")
        override fun onSkipToPrevious() = play("prev")
        override fun onSeekTo(pos: Long) = act("seek", pos)
        override fun onCustomAction(action: String, extras: Bundle?) = act(action)
      }, main)
    }
    focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
      .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
      .setOnAudioFocusChangeListener({ change ->
        when (change) {
          AudioManager.AUDIOFOCUS_LOSS -> { held = false; resume = false; act("pause"); check() }
          // A call or a spoken direction: carry on afterwards, but only if music was playing.
          AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> if (now?.mode == 2) { resume = true; held = false; main.removeCallbacks(enough); main.postDelayed(enough, 600_000); act("pause") }
          AudioManager.AUDIOFOCUS_GAIN -> if (resume) { resume = false; held = true; main.removeCallbacks(enough); play() }
        }
      }, main).build()
    // Headphones were pulled out: the room should not hear the rest.
    ContextCompat.registerReceiver(app, object : BroadcastReceiver() {
      override fun onReceive(context: Context, intent: Intent) { if (now?.mode == 2) act("pause") }
    }, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY), ContextCompat.RECEIVER_NOT_EXPORTED)
  }

  /** A key of the notification. It can outlive the program, and then there is nothing left to control. */
  fun press(context: Context, what: String?) {
    if (!::app.isInitialized) { context.getSystemService(NotificationManager::class.java).cancel(NOTE); return }
    when (what) { "play" -> play(); "next", "prev" -> play(what); "pause" -> pause(); "gone" -> if (now?.mode != 2) clear(); null -> Unit; else -> act(what) }
  }

  fun browse(url: String) {
    try { app.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) } catch (e: ActivityNotFoundException) { Logger.warn("Nothing opens $url") }
  }

  private fun drop() { if (resume) { resume = false; audio.abandonAudioFocusRequest(focus) } }
  private fun clear() { service?.leave() ?: notes.cancel(NOTE) }

  /** The person stops the music, also while a call holds it. */
  fun pause() { drop(); wish = false; act("pause"); check() }

  /** The state may have changed between asking for the service and its start. */
  fun check() { when (now?.mode) { 2 -> Unit; 1 -> if (!resume && !wish) service?.settle(note()); else -> clear() } }

  fun act(what: String, at: Long = 0) = Native.act(what, at)

  /** The system allows a service to start for a moment after a press on its controls, so it starts before the music does. */
  private fun play(what: String = "play") {
    if (now?.mode == 1) { wish = true; main.removeCallbacks(late); main.postDelayed(late, 10_000); raise() }
    act(what)
  }

  fun show(next: Now) {
    val old = now
    now = next
    if (next.mode == 0) { rest(); session.isActive = false; clear(); return }
    if (old == null || old.copy(at = 0, mode = 0, liked = false, speed = 1f) != next.copy(at = 0, mode = 0, liked = false, speed = 1f)) describe()
    val can = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_SEEK_TO
    val on = next.mode == 2
    session.setPlaybackState(PlaybackState.Builder().setActions(can)
      .setState(if (!on) PlaybackState.STATE_PAUSED else if (next.speed == 0f) PlaybackState.STATE_BUFFERING else PlaybackState.STATE_PLAYING, next.at, if (on) next.speed else 0f, SystemClock.elapsedRealtime())
      .addCustomAction("like", app.getString(if (next.liked) R.string.unlike else R.string.like), if (next.liked) R.drawable.ic_liked else R.drawable.ic_like).build())
    session.isActive = next.mode != 3
    when (next.mode) {
      2 -> {
        resume = false; wish = false; main.removeCallbacks(late); main.removeCallbacks(enough)
        // The service stands first: without it the system does not hand out the sound in the background.
        raise()
        // Without the right to sound, for instance during a call, the music waits.
        if (!held) { held = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED; if (!held) { act("pause"); return } }
        // A song that does not arrive keeps the device awake for ten minutes and no longer.
        awake.acquire(if (next.speed == 0f) 600_000L else 12 * 3_600_000L)
      }
      1 -> { rest(); if (resume || wish) service?.hold(note()) else service?.settle(note()) }
      // The web view asks for the sound itself and stops with the window.
      else -> { rest(); clear() }
    }
  }

  fun art(id: String, bitmap: Bitmap) { picture = id to bitmap; if (now?.id == id) { describe(); if (service != null) notes.notify(NOTE, note()) } }

  private fun rest() {
    if (awake.isHeld) awake.release()
    if (held && !resume) { held = false; audio.abandonAudioFocusRequest(focus) }
  }

  private fun raise() {
    val s = service
    if (s != null) { s.hold(note()); return }
    try { ContextCompat.startForegroundService(app, Intent(app, PlaybackService::class.java)) } catch (e: IllegalStateException) { Logger.warn("The playback service could not start: $e") }
  }

  private fun describe() {
    val n = now ?: return
    session.setMetadata(MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, n.title).putString(MediaMetadata.METADATA_KEY_ARTIST, n.by)
      .putString(MediaMetadata.METADATA_KEY_ALBUM, n.album).putLong(MediaMetadata.METADATA_KEY_DURATION, if (n.duration > 0) n.duration else -1)
      .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, picture?.takeIf { it.first == n.id }?.second).build())
  }

  private fun open() = PendingIntent.getActivity(app, 0, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE)
  private fun deed(what: String) = PendingIntent.getBroadcast(app, 0, Intent(app, Press::class.java).setData(Uri.fromParts("do", what, null)), PendingIntent.FLAG_IMMUTABLE)
  private fun key(icon: Int, name: Int, what: String) = Notification.Action.Builder(Icon.createWithResource(app, icon), app.getString(name), deed(what)).build()

  fun note(): Notification {
    val n = now; val on = n?.mode == 2
    return Notification.Builder(app, CHANNEL).setSmallIcon(R.drawable.ic_note).setContentTitle(n?.title).setContentText(n?.by)
      .setLargeIcon(picture?.takeIf { it.first == n?.id }?.second).setContentIntent(open()).setDeleteIntent(deed("gone"))
      .setVisibility(Notification.VISIBILITY_PUBLIC).setShowWhen(false).setOngoing(on).setCategory(Notification.CATEGORY_TRANSPORT)
      .addAction(key(R.drawable.ic_prev, R.string.prev, "prev"))
      .addAction(if (on) key(R.drawable.ic_pause, R.string.pause, "pause") else key(R.drawable.ic_play, R.string.play, "play"))
      .addAction(key(R.drawable.ic_next, R.string.next, "next"))
      .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0, 1, 2))
      .apply { if (Build.VERSION.SDK_INT >= 31) setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE) }.build()
  }
}

class Press : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) = Playback.press(context, intent.data?.schemeSpecificPart)
}

class PlaybackService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null
  override fun onCreate() { super.onCreate(); Playback.begin(this); Playback.service = this; hold(Playback.note()) }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int { hold(Playback.note()); Playback.check(); return START_NOT_STICKY }

  fun hold(note: Notification) {
    try {
      if (Build.VERSION.SDK_INT >= 29) startForeground(Playback.NOTE, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK) else startForeground(Playback.NOTE, note)
    } catch (e: IllegalStateException) { Logger.warn("The playback service could not come forward: $e") }
  }

  /** Paused: the controls stay, and can be swiped away. */
  fun settle(note: Notification) { stopForeground(STOP_FOREGROUND_DETACH); getSystemService(NotificationManager::class.java).notify(Playback.NOTE, note) }

  fun leave() { stopForeground(STOP_FOREGROUND_REMOVE); getSystemService(NotificationManager::class.java).cancel(Playback.NOTE); if (Playback.service === this) Playback.service = null; stopSelf() }

  /** Swiped out of the recent apps: the music goes on, unless the person wants it to end with the window. */
  override fun onTaskRemoved(rootIntent: Intent?) { if (!Native.stays()) { Playback.pause(); leave() } }

  override fun onDestroy() { if (Playback.service === this) Playback.service = null; super.onDestroy() }
}
