package io.github.bluecube97.kakaoantiad

import android.accessibilityservice.AccessibilityService
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Choreographer
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import io.github.bluecube97.kakaoantiad.core.Candidate
import io.github.bluecube97.kakaoantiad.core.Detect
import io.github.bluecube97.kakaoantiad.core.Rect
import io.github.bluecube97.kakaoantiad.core.Rules

/**
 * 카톡 화면의 광고 칸을 찾아 덮개로 가린다.
 *
 * - 카톡 이벤트(화면 전환·내용 변경·스크롤)가 오면 다음 프레임에 한 번만 다시 계산한다.
 * - 광고 칸은 뷰 ID·문구 검색(시스템 쪽 검색이라 노드 트리를 다 훑지 않는다)으로 찾는다.
 * - 이벤트 필터가 카톡뿐이라 카톡을 떠난 것은 이벤트로 알 수 없다.
 *   그래서 덮개가 떠 있는 동안만 짧은 주기로 앞에 있는 창이 카톡인지 확인하고, 아니면 덮개를 걷는다.
 * - 로그에는 덮개 위치와 걸린 시간만 남긴다(화면 내용은 남기지 않는다).
 */
class AdCoverService : AccessibilityService() {
    private val rules = Rules()
    private val main = Handler(Looper.getMainLooper())
    private var overlays: OverlayController? = null
    private var framePending = false
    private var lastEventTime = 0L

    private val frame = Choreographer.FrameCallback {
        framePending = false
        update()
    }

    private val leaveCheck = object : Runnable {
        override fun run() {
            val o = overlays ?: return
            if (!o.isShowing) return
            if (kakaoRoot() == null) {
                o.hideAll()
                Log.i(TAG, "cover off (left KakaoTalk)")
                return
            }
            main.postDelayed(this, LEAVE_CHECK_MS)
        }
    }

    override fun onServiceConnected() {
        overlays = OverlayController(this, getSystemService(WindowManager::class.java))
        Log.i(TAG, "service connected")
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent) {
        lastEventTime = event.eventTime
        if (!framePending) {
            framePending = true
            Choreographer.getInstance().postFrameCallback(frame)
        }
    }

    override fun onInterrupt() = Unit

    override fun onDestroy() {
        main.removeCallbacksAndMessages(null)
        overlays?.hideAll()
        overlays = null
        super.onDestroy()
    }

    private fun update() {
        val o = overlays ?: return
        val started = SystemClock.uptimeMillis()
        val root = kakaoRoot()
        val rects = if (root == null) emptyList() else Detect.covers(
            collect(root),
            rules,
            root.screenBounds(),
            resources.displayMetrics.density,
        )
        val changed = try {
            o.show(rects)
        } catch (e: RuntimeException) {
            // 덮개 창을 못 띄우면(시스템이 거부 등) 카톡을 가리지 않은 상태로 둔다.
            Log.w(TAG, "overlay failed: ${e.javaClass.simpleName}")
            o.runCatching { hideAll() }
            false
        }
        if (changed) {
            val now = SystemClock.uptimeMillis()
            Log.i(TAG, "cover ${rects.joinToString()} (event→applied ${now - lastEventTime}ms, work ${now - started}ms)")
        }
        if (o.isShowing) {
            main.removeCallbacks(leaveCheck)
            main.postDelayed(leaveCheck, LEAVE_CHECK_MS)
        }
    }

    /** 지금 앞에 있는 창이 카톡이면 그 루트 노드. */
    private fun kakaoRoot(): AccessibilityNodeInfo? =
        rootInActiveWindow?.takeIf { it.packageName?.toString() == rules.packageName }

    private fun collect(root: AccessibilityNodeInfo): List<Candidate> {
        val found = ArrayList<AccessibilityNodeInfo>()
        rules.adViewIds.forEach { found += root.findAccessibilityNodeInfosByViewId(it) }
        rules.adMarkers.forEach { found += root.findAccessibilityNodeInfosByText(it) }
        return found.map {
            Candidate(
                viewId = it.viewIdResourceName,
                text = it.text?.toString(),
                description = it.contentDescription?.toString(),
                bounds = it.screenBounds(),
                visibleToUser = it.isVisibleToUser,
            )
        }
    }

    private fun AccessibilityNodeInfo.screenBounds(): Rect {
        val r = android.graphics.Rect()
        getBoundsInScreen(r)
        return Rect(r.left, r.top, r.right, r.bottom)
    }

    private companion object {
        const val TAG = "KakaoAntiAD"
        const val LEAVE_CHECK_MS = 150L
    }
}
