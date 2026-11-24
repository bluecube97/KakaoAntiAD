package io.github.bluecube97.kakaoantiad.core

/** 화면 좌표(px) 사각형. 오른쪽·아래 경계는 포함하지 않는다(android.graphics.Rect와 같다). */
data class Rect(val left: Int, val top: Int, val right: Int, val bottom: Int) {
    val width: Int get() = right - left
    val height: Int get() = bottom - top
    val isEmpty: Boolean get() = width <= 0 || height <= 0

    fun intersect(other: Rect): Rect? {
        val r = Rect(
            maxOf(left, other.left),
            maxOf(top, other.top),
            minOf(right, other.right),
            minOf(bottom, other.bottom),
        )
        return if (r.isEmpty) null else r
    }

    fun overlaps(other: Rect): Boolean = intersect(other) != null

    fun union(other: Rect): Rect = Rect(
        minOf(left, other.left),
        minOf(top, other.top),
        maxOf(right, other.right),
        maxOf(bottom, other.bottom),
    )

    /**
     * 이 사각형에서 [other]와 겹치는 부분을 뺀 나머지.
     *
     * 위·아래 띠(폭 전체)와, 겹친 높이 안의 왼쪽·오른쪽 조각으로 나눈다. 빈 조각은 버린다(최대 4개).
     */
    fun subtract(other: Rect): List<Rect> {
        val cut = intersect(other) ?: return listOf(this)
        return listOf(
            Rect(left, top, right, cut.top),
            Rect(left, cut.bottom, right, bottom),
            Rect(left, cut.top, cut.left, cut.bottom),
            Rect(cut.right, cut.top, right, cut.bottom),
        ).filterNot { it.isEmpty }
    }

    override fun toString(): String = "[$left,$top-$right,$bottom]"
}
