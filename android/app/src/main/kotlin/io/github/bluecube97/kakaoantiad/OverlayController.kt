package io.github.bluecube97.kakaoantiad

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.PixelFormat
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import io.github.bluecube97.kakaoantiad.core.Rect

/**
 * 광고 칸 위에 띄우는 덮개 창들.
 *
 * - TYPE_ACCESSIBILITY_OVERLAY: 접근성 서비스만 띄울 수 있고 '다른 앱 위에 표시' 권한이 필요 없다.
 * - 덮개는 터치를 받아 버린다. 가린 광고가 실수로 눌리지 않게 하기 위해서다.
 * - 같은 개수면 창을 다시 만들지 않고 위치·크기만 바꾼다(스크롤을 따라갈 때 깜빡임을 줄인다).
 * - 창 제목을 [TITLE]로 달고, 최근에 놓은 자리를 기억한다. 창 목록에서 접근성 덮개 창 가운데 어느 것이
 *   내 것인지 가려내는 데 쓴다(Android 16 실기기에서는 제목이 창 목록에 온다. 오지 않는 기기에 대비해 자리도 본다).
 */
class OverlayController(private val context: Context, private val wm: WindowManager) {
    private val views = ArrayList<View>()
    private var current: List<Rect> = emptyList()
    private val recent = ArrayDeque<Rect>()

    val isShowing: Boolean get() = views.isNotEmpty()

    /** [rects]만큼 덮개를 맞춘다. 바뀐 것이 없으면 false. 창 관리자가 거부하면 예외가 난다(호출한 쪽이 [hideAll]). */
    fun show(rects: List<Rect>): Boolean {
        if (rects == current) return false
        rects.forEach(::remember)
        while (views.size > rects.size) wm.removeViewImmediate(views.removeAt(views.lastIndex))
        rects.forEachIndexed { i, r ->
            if (i < views.size) {
                wm.updateViewLayout(views[i], params(r))
            } else {
                val v = coverView()
                wm.addView(v, params(r))
                views += v
            }
        }
        current = rects
        return true
    }

    /** 덮개를 모두 걷는다. 창 하나를 떼다 실패해도 나머지를 떼고 상태를 비운다. */
    fun hideAll() {
        views.forEach { v -> runCatching { wm.removeViewImmediate(v) } }
        views.clear()
        current = emptyList()
    }

    /** 최근에 이 자리에 덮개를 놓았는가. */
    fun placedRecently(r: Rect): Boolean = r in recent

    /** 밤 모드 전환 등으로 덮개 색이 바뀌었을 때 다시 칠한다. */
    fun recolor() {
        val color = context.getColor(R.color.cover)
        views.forEach { it.setBackgroundColor(color) }
    }

    private fun remember(r: Rect) {
        if (r in recent) return
        recent.addLast(r)
        if (recent.size > RECENT_MAX) recent.removeFirst()
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun coverView(): View = View(context).apply {
        setBackgroundColor(context.getColor(R.color.cover))
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        setOnTouchListener { _, _ -> true }
    }

    @SuppressLint("RtlHardcoded") // LEFT가 맞다(아래 주석)
    private fun params(r: Rect) = WindowManager.LayoutParams(
        r.width,
        r.height,
        WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
        WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
            WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
        PixelFormat.OPAQUE,
    ).apply {
        // START가 아니라 LEFT: 오른쪽→왼쪽 언어 설정에서도 x가 화면 왼쪽 기준이어야 접근성 좌표와 맞는다.
        gravity = Gravity.TOP or Gravity.LEFT
        x = r.left
        y = r.top
        title = TITLE
        // 상태 표시줄·노치 때문에 좌표가 밀리지 않게, 덮개는 화면 좌표 그대로 놓는다.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            fitInsetsTypes = 0
            layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
    }

    companion object {
        /** 덮개 창 제목. devcheck.py의 COVER_TITLE과 같아야 한다. */
        const val TITLE = "KakaoAntiAD cover"

        /** 매 프레임 따라가는 동안 창 목록이 몇 프레임 늦어도 내 덮개를 알아볼 만큼. */
        private const val RECENT_MAX = 64
    }
}
