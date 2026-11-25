package io.github.bluecube97.kakaoantiad

import android.Manifest
import android.accessibilityservice.AccessibilityService
import android.annotation.SuppressLint
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.graphics.Region
import android.graphics.RegionIterator
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Choreographer
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import io.github.bluecube97.kakaoantiad.core.Candidate
import io.github.bluecube97.kakaoantiad.core.Detect
import io.github.bluecube97.kakaoantiad.core.Occlusion
import io.github.bluecube97.kakaoantiad.core.Rect
import io.github.bluecube97.kakaoantiad.core.Rules
import io.github.bluecube97.kakaoantiad.core.TrackStats

/**
 * 카톡 화면의 광고 칸을 찾아 덮개로 가린다.
 *
 * 1. 찾기: 카톡 이벤트(화면 전환·내용 변경·스크롤)가 오면 다음 프레임에 한 번 광고 칸 노드를 찾는다.
 *    뷰 ID로 먼저 찾고, 없을 때만 문구로 찾는다(둘 다 시스템 쪽 검색이지만 카톡 UI 스레드를 잠깐 쓴다).
 * 2. 따라가기: 앱은 스크롤 이벤트를 100ms 간격으로 묶어 보낸다. 그래서 광고 칸이 움직이는 동안은
 *    찾아 둔 노드의 위치만 매 프레임 다시 읽어 덮개를 옮기고, 멈추면 그만둔다.
 * 3. 피하기: 덮개 창은 상태 표시줄·알림·볼륨 창·PIP보다도 위층에 뜬다. 카톡 창보다 위에 있는
 *    창의 영역은 덮개에서 뺀다.
 * 4. 이탈·복귀: 이벤트 필터가 카톡뿐이라 카톡이 앞에서 사라진 것은 이벤트로 알 수 없다. 덮을 광고가
 *    있는 동안 짧은 주기로 확인해, 카톡이 앞에 없으면 덮개를 걷는다. 알림창처럼 잠깐 가려진 것일
 *    수 있으므로 한동안 더 지켜보다가, 카톡이 다시 앞에 오면 광고 칸을 다시 찾는다.
 *    화면이 꺼지면 감시를 멈추고, 켜지면 다시 찾는다.
 *
 * 로그에는 덮개 위치·위에 뜬 창 영역·걸린 시간만 남긴다(화면 내용은 남기지 않는다).
 */
class AdCoverService : AccessibilityService() {
    private val rules = Rules()
    private val main = Handler(Looper.getMainLooper())
    private var overlays: OverlayController? = null

    /**
     * 창 목록이 늘 최신인가(API 33+에서 접근성 캐시를 껐을 때).
     * 그러면 카톡이 앞에 있는지를 창 목록으로 본다(카톡에 묻지 않아 가볍다). 아니면 루트 노드로 본다.
     */
    private var freshWindows = false

    /** 광고 칸이 움직이는 동안 매 프레임 따라간다. 디버그 빌드에서는 비교 시험을 위해 adb로 끌 수 있다. */
    private var followScroll = true

    /** 디버그 빌드: 덮개가 바뀔 때마다·움직임이 멈출 때마다 로그를 남긴다(실기기 측정용). */
    private var verbose = false

    // 마지막으로 찾은 광고 칸과 그 주변 상태
    private var kakaoWindowId = -1
    private var windowBounds: Rect? = null
    private var lastKakaoBounds: Rect? = null
    private var adNodes: List<AccessibilityNodeInfo> = emptyList()
    private var adRects: List<Rect> = emptyList()
    private var obstacles: List<Rect> = emptyList()

    /** 카톡이 앞에서 사라진 시각(0이면 앞에 있다). */
    private var awaySince = 0L

    private var framePending = false
    private var searchPending = false
    private var watchPending = false
    private var lastEventTime = 0L
    private var followUntil = 0L
    private val stats = TrackStats()
    private val receivers = ArrayList<BroadcastReceiver>()

    private val frame = Choreographer.FrameCallback { onFrame() }
    private val watch = Runnable {
        watchPending = false
        watchTick()
    }
    private val summarize = Runnable {
        if (verbose && stats.updates > 1) Log.i(TAG, "track (${mode()}): ${stats.summary()}")
        stats.reset()
    }

    override fun onServiceConnected() {
        overlays = OverlayController(this, getSystemService(WindowManager::class.java))
        freshWindows = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && setCacheEnabled(false)
        verbose = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        registerScreenReceiver()
        if (verbose) registerDebugReceiver()
        Log.i(TAG, "service connected (freshWindows=$freshWindows, ${mode()})")
        // 카톡이 이미 앞에 있는 채로 켜지면 카톡 이벤트가 올 때까지 덮개가 없으므로 한 번 찾는다.
        main.post { search("connect") }
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent) {
        lastEventTime = event.eventTime
        searchPending = true
        requestFrame()
    }

    override fun onInterrupt() = Unit

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        // 밤 모드가 바뀌면 덮개 색을, 화면이 돌면 위치를 새로 맞춘다.
        overlays?.recolor()
        searchPending = true
        requestFrame()
    }

    override fun onDestroy() {
        main.removeCallbacksAndMessages(null)
        Choreographer.getInstance().removeFrameCallback(frame)
        receivers.forEach { runCatching { unregisterReceiver(it) } }
        receivers.clear()
        overlays?.hideAll()
        overlays = null
        super.onDestroy()
    }

    private fun requestFrame() {
        if (framePending) return
        framePending = true
        Choreographer.getInstance().postFrameCallback(frame)
    }

    private fun onFrame() {
        framePending = false
        if (searchPending) {
            searchPending = false
            search("event")
        } else if (SystemClock.uptimeMillis() < followUntil) {
            follow()
        }
        if (SystemClock.uptimeMillis() < followUntil) requestFrame()
    }

    /** 앞에 있는 카톡 창에서 광고 칸을 새로 찾는다. [why]는 로그용(event·watch·follow). */
    private fun search(why: String) {
        val started = SystemClock.uptimeMillis()
        val root = kakaoRoot() ?: return goAway()
        kakaoWindowId = root.windowId
        val above = frontObstacles() ?: return goAway()
        awaySince = 0
        setObstacles(above)
        val window = root.screenBounds()
        windowBounds = window
        adNodes = findAdNodes(root)
        setAd(Detect.covers(adNodes.map { it.toCandidate() }, rules, window, density()), started, why)
    }

    /** 찾아 둔 광고 칸 노드의 위치만 다시 읽어 덮개를 옮긴다. 노드가 사라졌으면 새로 찾는다. */
    private fun follow() {
        val window = windowBounds ?: return
        val started = SystemClock.uptimeMillis()
        if (adNodes.isEmpty() || !adNodes.all { it.refresh() }) return search("follow")
        setAd(Detect.covers(adNodes.map { it.toCandidate() }, rules, window, density()), started, "follow")
    }

    private fun setAd(rects: List<Rect>, started: Long, why: String) {
        val now = SystemClock.uptimeMillis()
        val moved = rects != adRects
        adRects = rects
        when {
            rects.isEmpty() -> followUntil = 0
            moved && followScroll -> followUntil = now + FOLLOW_MS
        }
        if (moved) {
            stats.record(now, rects.firstOrNull()?.top)
            main.removeCallbacks(summarize)
            main.postDelayed(summarize, SUMMARY_DELAY_MS)
        }
        if (apply() && verbose) {
            val timing = if (why == "event") "event→applied ${now - lastEventTime}ms" else why
            Log.d(TAG, "ad $rects (${timing}, work ${now - started}ms)")
        }
    }

    /** 지금 아는 광고 칸·위에 뜬 창으로 덮개를 맞춘다. 덮개가 바뀌었으면 true. */
    private fun apply(): Boolean {
        val o = overlays ?: return false
        val parts = if (awaySince != 0L) emptyList() else Occlusion.visibleParts(adRects, obstacles)
        val wasShowing = o.isShowing
        val changed = try {
            o.show(parts)
        } catch (e: RuntimeException) {
            // 덮개 창을 못 띄우면(시스템이 거부 등) 카톡을 가리지 않은 상태로 둔다.
            Log.w(TAG, "overlay failed: ${e.javaClass.simpleName}")
            o.hideAll()
            false
        }
        if (o.isShowing != wasShowing) Log.i(TAG, if (o.isShowing) "cover on $parts" else "cover off")
        scheduleWatch()
        return changed
    }

    /** 카톡이 앞에 없다: 덮개를 걷고, 돌아오는지 한동안 지켜본다. */
    private fun goAway() {
        if (awaySince == 0L) awaySince = SystemClock.uptimeMillis()
        followUntil = 0
        apply()
    }

    /** 덮을 광고가 있는 동안 주기적으로 카톡이 앞에 있는지, 위에 뜬 창이 바뀌었는지 본다. */
    private fun watchTick() {
        if (adRects.isEmpty()) return
        if (awaySince != 0L && SystemClock.uptimeMillis() - awaySince > AWAY_WATCH_MS) {
            forget()
            Log.i(TAG, "stop watching (KakaoTalk not back)")
            return
        }
        val above = frontObstacles()
        when {
            above == null -> goAway()
            // 카톡이 다시 앞에 왔다. 그사이 화면이 바뀌었을 수 있으니 다시 찾는다.
            awaySince != 0L -> search("watch")
            above != obstacles -> {
                setObstacles(above)
                apply()
            }
            else -> scheduleWatch()
        }
    }

    private fun setObstacles(above: List<Rect>) {
        if (above != obstacles) Log.i(TAG, "windows above KakaoTalk: $above")
        obstacles = above
    }

    private fun scheduleWatch() {
        if (watchPending || adRects.isEmpty()) return
        watchPending = true
        main.postDelayed(watch, if (awaySince != 0L) AWAY_POLL_MS else WATCH_MS)
    }

    private fun forget() {
        adNodes = emptyList()
        adRects = emptyList()
        obstacles = emptyList()
        awaySince = 0
        followUntil = 0
        main.removeCallbacks(watch)
        watchPending = false
        overlays?.hideAll()
    }

    /** 지금 앞(활성 창)에 있는 창이 카톡이면 그 루트 노드. */
    private fun kakaoRoot(): AccessibilityNodeInfo? =
        rootInActiveWindow?.takeIf { it.packageName?.toString() == rules.packageName }

    /**
     * 카톡 창이 앞(활성 창)에 있으면 그 위에 떠 있는 창들의 영역, 아니면 null.
     *
     * - 내 덮개 창은 뺀다. 접근성 덮개 창 가운데 제목이 내 덮개 제목이거나, 최근에 내가 놓은 자리와
     *   정확히 같은 것을 내 것으로 본다. 다른 접근성 앱의 떠 있는 버튼 등은 피해야 할 창이다.
     *   자리만으로 알아보면, 덮개가 막 놓이거나 옮겨지는 동안 창 목록의 영역이 놓은 자리와 달라
     *   내 덮개를 피해야 할 창으로 보고 덮개를 쪼개는 되먹임이 생긴다(실기기 Android 16에서 약 2초).
     * - API 33 미만은 캐시를 끌 수 없어 창 목록이 낡았을 수 있다. 앞에 있는지는 루트 노드로 보고,
     *   창 목록에서 카톡 창을 못 찾으면 피하기 없이 덮는다.
     */
    private fun frontObstacles(): List<Rect>? {
        val all = windows
        val kakao = all.firstOrNull { it.id == kakaoWindowId }
        val front = if (freshWindows) kakao?.isActive == true else kakaoRoot() != null
        if (!front) return null
        if (kakao == null) return emptyList()
        // 카톡 창이 열리거나 돌아오는 동안 창 자체가 확대되며 움직인다. 그 도중에 찾은 광고 칸과 창 영역은
        // 줄어든 값이고, 따라가기는 그 창 영역으로 광고 칸을 자른다. 그래서 창 영역이 바뀌면 다음 프레임에
        // 창 영역부터 새로 찾는다(아니면 다음 카톡 이벤트까지 덮개가 좁게 남는다).
        val kakaoBounds = kakao.bounds()
        if (kakaoBounds != lastKakaoBounds) {
            lastKakaoBounds = kakaoBounds
            if (adRects.isNotEmpty()) {
                searchPending = true
                requestFrame()
            }
        }
        return all
            .filter { it.layer > kakao.layer && !isOwnCover(it) }
            .flatMap { it.areaRects() }
    }

    private fun isOwnCover(w: AccessibilityWindowInfo): Boolean {
        if (w.type != AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY) return false
        val byPlace = overlays?.placedRecently(w.bounds()) == true
        val byTitle = w.title?.toString() == OverlayController.TITLE
        if (verbose && byTitle && !byPlace) Log.d(TAG, "own cover by title only: ${w.bounds()}")
        return byTitle || byPlace
    }

    private fun findAdNodes(root: AccessibilityNodeInfo): List<AccessibilityNodeInfo> {
        fun List<AccessibilityNodeInfo>.matching() = filter { Detect.matches(it.toCandidate(), rules) }.distinct()
        val byId = rules.adViewIds.flatMap { root.findAccessibilityNodeInfosByViewId(it) }.matching()
        if (byId.isNotEmpty()) return byId
        // 뷰 ID가 바뀐 경우에 대비한 문구 검색. 카톡 UI 스레드에서 트리를 훑으므로 뷰 ID로 못 찾았을 때만.
        return rules.adMarkers.flatMap { root.findAccessibilityNodeInfosByText(it) }.matching()
    }

    private fun AccessibilityNodeInfo.toCandidate() = Candidate(
        viewId = viewIdResourceName,
        text = text?.toString(),
        description = contentDescription?.toString(),
        bounds = screenBounds(),
        visibleToUser = isVisibleToUser,
    )

    private fun AccessibilityNodeInfo.screenBounds(): Rect {
        val r = android.graphics.Rect()
        getBoundsInScreen(r)
        return Rect(r.left, r.top, r.right, r.bottom)
    }

    private fun AccessibilityWindowInfo.bounds(): Rect {
        val r = android.graphics.Rect()
        getBoundsInScreen(r)
        return Rect(r.left, r.top, r.right, r.bottom)
    }

    /** 창이 차지하는 영역. API 33+는 터치 영역(알림이 뜬 상태 표시줄 창이면 알림 부분만), 그 아래는 창 사각형. */
    private fun AccessibilityWindowInfo.areaRects(): List<Rect> {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return listOf(bounds())
        val region = Region()
        getRegionInScreen(region)
        val out = ArrayList<Rect>()
        val r = android.graphics.Rect()
        val it = RegionIterator(region)
        while (it.next(r)) out += Rect(r.left, r.top, r.right, r.bottom)
        return out
    }

    private fun density() = resources.displayMetrics.density

    private fun mode() = if (followScroll) "follow" else "event-only"

    /** 화면이 꺼지면 감시를 멈추고(잠금 없이 꺼진 경우에도 카톡이 포커스를 쥐고 있다), 켜지면 다시 찾는다. */
    @SuppressLint("UnspecifiedRegisterReceiverFlag")
    private fun registerScreenReceiver() {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                when (intent.action) {
                    Intent.ACTION_SCREEN_OFF -> forget()
                    Intent.ACTION_SCREEN_ON -> {
                        searchPending = true
                        requestFrame()
                    }
                }
            }
        }
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF)
            addAction(Intent.ACTION_SCREEN_ON)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(receiver, filter)
        }
        receivers += receiver
    }

    /**
     * 디버그 빌드 전용 비교 스위치. DUMP 권한을 가진 쪽(adb 셸)만 보낼 수 있다.
     * `adb shell am broadcast -a <ACTION_DEBUG> -p <패키지> --ez follow_scroll false`
     */
    @SuppressLint("UnspecifiedRegisterReceiverFlag")
    private fun registerDebugReceiver() {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.hasExtra(EXTRA_FOLLOW)) {
                    followScroll = intent.getBooleanExtra(EXTRA_FOLLOW, true)
                    followUntil = 0
                }
                Log.i(TAG, "debug: freshWindows=$freshWindows, ${mode()}")
            }
        }
        val filter = IntentFilter(ACTION_DEBUG)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(receiver, filter, Manifest.permission.DUMP, null, Context.RECEIVER_EXPORTED)
        } else {
            registerReceiver(receiver, filter, Manifest.permission.DUMP, null)
        }
        receivers += receiver
    }

    private companion object {
        const val TAG = "KakaoAntiAD"
        const val ACTION_DEBUG = "io.github.bluecube97.kakaoantiad.DEBUG"
        const val EXTRA_FOLLOW = "follow_scroll"

        /** 광고 칸이 마지막으로 움직인 뒤 이만큼 더 매 프레임 따라간다. */
        const val FOLLOW_MS = 250L

        /** 카톡이 앞에 있는 동안 확인하는 주기. */
        const val WATCH_MS = 100L

        /** 카톡이 앞에서 사라진 뒤 돌아오는지 보는 주기와 기간. */
        const val AWAY_POLL_MS = 250L
        const val AWAY_WATCH_MS = 30_000L

        /** 움직임이 멈추고 이만큼 지나면 따라가기 통계를 한 줄로 남긴다. */
        const val SUMMARY_DELAY_MS = 500L
    }
}
