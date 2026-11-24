package io.github.bluecube97.kakaoantiad.core

/**
 * 접근성 검색(뷰 ID·문구)으로 찾은 노드 하나.
 *
 * [bounds]는 화면 좌표이며, 시스템이 부모 영역으로 이미 잘라 준 값이다
 * (목록 밖으로 일부 스크롤된 광고는 보이는 부분만 들어온다).
 */
data class Candidate(
    val viewId: String?,
    val text: String?,
    val description: String?,
    val bounds: Rect,
    val visibleToUser: Boolean,
)

object Detect {
    /**
     * 가릴 사각형 목록을 고른다.
     *
     * - 규칙의 뷰 ID나 문구와 맞고, 사용자에게 보이는 노드만 쓴다.
     * - 창 영역으로 자른다. 창 폭의 [Rules.minWidthRatio]보다 좁으면 버린다(배지·버튼 오탐 방지).
     * - 높이가 [Rules.maxHeightDp]를 넘으면 버린다(구조가 바뀐 화면을 통째로 가리지 않기 위해).
     * - 겹치는 사각형은 하나로 합친다(같은 광고 칸을 뷰 ID와 문구로 두 번 찾은 경우).
     */
    fun covers(candidates: List<Candidate>, rules: Rules, window: Rect, density: Float): List<Rect> {
        val minWidth = (window.width * rules.minWidthRatio).toInt()
        val maxHeight = (rules.maxHeightDp * density).toInt()
        val hits = candidates
            .asSequence()
            .filter { it.visibleToUser && matches(it, rules) }
            .mapNotNull { it.bounds.intersect(window) }
            .filter { it.width >= minWidth && it.height <= maxHeight }
            .sortedBy { it.top }
            .toList()
        return merge(hits)
    }

    /** 뷰 ID나 문구가 규칙과 맞는 노드인가(보임·크기는 따지지 않는다). */
    fun matches(c: Candidate, rules: Rules): Boolean =
        (c.viewId != null && c.viewId in rules.adViewIds) ||
            rules.adMarkers.any { it == c.description || it == c.text }

    private fun merge(sorted: List<Rect>): List<Rect> {
        val out = ArrayList<Rect>()
        for (r in sorted) {
            val i = out.indexOfFirst { it.overlaps(r) }
            if (i >= 0) out[i] = out[i].union(r) else out += r
        }
        return out
    }
}
