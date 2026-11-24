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
 */
class OverlayController(private val context: Context, private val wm: WindowManager) {
    private val views = ArrayList<View>()
    private var current: List<Rect> = emptyList()

    val isShowing: Boolean get() = views.isNotEmpty()

    /** [rects]만큼 덮개를 맞춘다. 바뀐 것이 없으면 false. */
    fun show(rects: List<Rect>): Boolean {
        if (rects == current) return false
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

    fun hideAll() {
        show(emptyList())
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun coverView(): View = View(context).apply {
        setBackgroundColor(context.getColor(R.color.cover))
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        setOnTouchListener { _, _ -> true }
    }

    private fun params(r: Rect) = WindowManager.LayoutParams(
        r.width,
        r.height,
        WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
        WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
            WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
        PixelFormat.OPAQUE,
    ).apply {
        gravity = Gravity.TOP or Gravity.START
        x = r.left
        y = r.top
        title = "KakaoAntiAD cover"
        // 상태 표시줄·노치 때문에 좌표가 밀리지 않게, 덮개는 화면 좌표 그대로 놓는다.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            fitInsetsTypes = 0
            layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
    }
}
