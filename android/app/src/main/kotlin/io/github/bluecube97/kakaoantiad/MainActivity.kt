package io.github.bluecube97.kakaoantiad

import android.app.Activity
import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.util.TypedValue
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

/** 화면 하나: 서비스가 켜져 있는지 보여 주고, 접근성 설정으로 보낸다. */
class MainActivity : Activity() {
    private lateinit var status: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pad = dp(24)
        status = TextView(this).apply { setTextSize(TypedValue.COMPLEX_UNIT_SP, 18f) }
        val open = Button(this).apply {
            text = getString(R.string.open_settings)
            setOnClickListener { startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) }
        }
        val note = TextView(this).apply {
            text = getString(R.string.note)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        }
        setContentView(
            LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                fitsSystemWindows = true
                setPadding(pad, pad, pad, pad)
                addView(status)
                addView(open, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(16) })
                addView(note, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(24) })
            },
        )
    }

    override fun onResume() {
        super.onResume()
        status.text = getString(if (serviceEnabled()) R.string.status_on else R.string.status_off)
    }

    private fun serviceEnabled(): Boolean {
        val enabled = Settings.Secure.getString(contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES)
            ?: return false
        val me = ComponentName(this, AdCoverService::class.java)
        return enabled.split(':').any { ComponentName.unflattenFromString(it) == me }
    }

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()
}
