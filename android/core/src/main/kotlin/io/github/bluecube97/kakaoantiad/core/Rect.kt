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

    override fun toString(): String = "[$left,$top-$right,$bottom]"
}
