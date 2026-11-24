package io.github.bluecube97.kakaoantiad.core

/**
 * 광고 칸이 움직이는 동안 덮개가 얼마나 띄엄띄엄 따라갔는지 잰다(시험 로그용).
 *
 * 덮개는 갱신 사이에는 제자리에 있으므로, 한 번에 건너뛴 거리([maxJump])가 그동안 광고와
 * 어긋날 수 있었던 최대 거리에 가깝다. [maxGap]은 갱신 사이 최대 간격이다.
 */
class TrackStats {
    var updates = 0
        private set
    var maxJump = 0
        private set
    var maxGap = 0L
        private set
    private var firstTime = 0L
    private var lastTime = 0L
    private var lastTop: Int? = null

    /** 덮개 위치가 바뀐 시각(ms)과 광고 칸 윗변(없으면 null)을 기록한다. */
    fun record(timeMs: Long, top: Int?) {
        if (updates == 0) firstTime = timeMs else maxGap = maxOf(maxGap, timeMs - lastTime)
        val prev = lastTop
        if (prev != null && top != null) maxJump = maxOf(maxJump, kotlin.math.abs(top - prev))
        lastTime = timeMs
        lastTop = top
        updates++
    }

    fun summary(): String = "updates=$updates span=${lastTime - firstTime}ms maxGap=${maxGap}ms maxJump=${maxJump}px"

    fun reset() {
        updates = 0
        maxJump = 0
        maxGap = 0
        firstTime = 0
        lastTime = 0
        lastTop = null
    }
}
