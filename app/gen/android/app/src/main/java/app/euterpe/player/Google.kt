package app.euterpe.player

import android.accounts.Account
import android.accounts.AccountManager
import android.app.Activity
import android.content.ActivityNotFoundException
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.ClearTokenRequest
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.common.api.Scope
import com.google.android.gms.tasks.Tasks
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/** Permission for the shared folder from the accounts on this phone. The person chooses and agrees in the system's own windows; no password or lasting key comes in here. */
object Google {
  private const val FOLDER = "https://www.googleapis.com/auth/drive.appdata"
  internal var window: MainActivity? = null

  fun works() = Playback.context?.let { GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(it) == ConnectionResult.SUCCESS } ?: false

  fun choose(): Boolean { val w = window ?: return false; w.runOnUiThread { w.asking.start() }; return true }

  private fun wish(who: String) = AuthorizationRequest.builder().setRequestedScopes(listOf(Scope(FOLDER))).setAccount(Account(who, "com.google")).build()

  private fun why(e: Throwable?) = when ((e as? ApiException)?.statusCode) {
    CommonStatusCodes.NETWORK_ERROR, CommonStatusCodes.TIMEOUT -> "offline"
    CommonStatusCodes.CANCELED -> "cancel"
    CommonStatusCodes.SIGN_IN_REQUIRED, CommonStatusCodes.INVALID_ACCOUNT -> "signed_out"
    else -> "google"
  }

  /** Waits for the services, so it must not run on the main thread. An answer that begins with "!" is a reason. */
  fun token(who: String, old: String): String {
    val client = Identity.getAuthorizationClient(Playback.context ?: return "!google")
    // A token that cannot be cleared runs out by itself.
    if (old.isNotEmpty()) try { Tasks.await(client.clearToken(ClearTokenRequest.builder().setToken(old).build()), 10, TimeUnit.SECONDS) } catch (e: ExecutionException) { } catch (e: TimeoutException) { }
    val ask = {
      try {
        val r = Tasks.await(client.authorize(wish(who)), 25, TimeUnit.SECONDS)
        if (r.hasResolution()) "!signed_out" else r.accessToken ?: "!google"
      } catch (e: ExecutionException) { "!" + why(e.cause) } catch (e: TimeoutException) { "!offline" }
    }
    // Nobody can cancel a request without a window. For an account that has left the phone the services answer with this.
    val first = ask(); if (first != "!cancel") return first
    Thread.sleep(1500); return ask().let { if (it == "!cancel") "!signed_out" else it }
  }

  /** The two windows, one after the other. They have to be registered while the activity is being made. */
  class Asking(private val w: MainActivity) {
    private var who = ""
    private val pick = w.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
      who = r.data?.getStringExtra(AccountManager.KEY_ACCOUNT_NAME).orEmpty()
      if (r.resultCode != Activity.RESULT_OK || who.isEmpty()) Native.chosen("", "cancel") else agree()
    }
    private val consent = w.registerForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { r ->
      try { done(Identity.getAuthorizationClient(w).getAuthorizationResultFromIntent(r.data)) } catch (e: ApiException) { Native.chosen("", why(e).let { if (it == "google") "none" else it }) }
    }

    fun start() {
      val i = AccountManager.newChooseAccountIntent(null, null, arrayOf("com.google"), null, null, null, null)
      try { pick.launch(i) } catch (e: ActivityNotFoundException) { Native.chosen("", "none") }
    }

    private fun agree() {
      Identity.getAuthorizationClient(w).authorize(wish(who)).addOnSuccessListener { r ->
        val more = r.pendingIntent
        if (r.hasResolution() && more != null) consent.launch(IntentSenderRequest.Builder(more.intentSender).build()) else done(r)
      }.addOnFailureListener { e -> Native.chosen("", why(e).let { if (it == "google") "none" else it }) }
    }

    /** The box for the folder can be left empty. */
    private fun done(r: AuthorizationResult) = if (FOLDER in r.grantedScopes) Native.chosen(who, "") else Native.chosen("", "denied")
  }
}
