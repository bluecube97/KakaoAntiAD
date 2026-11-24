package io.github.bluecube97.kakaoantiad.core

/**
 * 덮개가 카톡 위에 떠 있는 다른 창을 가리지 않게 한다.
 *
 * 접근성 덮개 창은 상태 표시줄·알림창·볼륨 창·PIP보다도 위층에 뜬다. 그래서 광고 칸에서
 * 그런 창과 겹치는 부분은 빼고 덮는다. 상태 표시줄처럼 투명한 창 밑으로는 광고가 비쳐 보이지만,
 * 덮으면 시계를 가리고 알림창을 끌어내리는 터치까지 막으므로 그쪽을 감수한다.
 */
object Occlusion {
    /** [covers]에서 [obstacles]와 겹치는 부분을 뺀 조각들. 위→아래, 왼쪽→오른쪽 순. */
    fun visibleParts(covers: List<Rect>, obstacles: List<Rect>): List<Rect> {
        var parts = covers
        for (o in obstacles) parts = parts.flatMap { it.subtract(o) }
        return parts.sortedWith(compareBy({ it.top }, { it.left }))
    }
}
