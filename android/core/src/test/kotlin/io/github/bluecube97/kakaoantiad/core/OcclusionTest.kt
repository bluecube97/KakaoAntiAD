package io.github.bluecube97.kakaoantiad.core

import org.junit.Assert.assertEquals
import org.junit.Test

/** 화면 1080×2340 기준. 광고 칸 위치는 카톡 26.10.1 실측값이다. */
class OcclusionTest {
    private val ad = Rect(0, 392, 1080, 654)

    @Test
    fun `겹치는 창이 없으면 그대로 덮는다`() {
        assertEquals(listOf(ad), Occlusion.visibleParts(listOf(ad), emptyList()))
        assertEquals(listOf(ad), Occlusion.visibleParts(listOf(ad), listOf(Rect(0, 2200, 1080, 2340))))
    }

    @Test
    fun `스크롤로 상태 표시줄 밑까지 올라간 광고는 상태 표시줄 아래만 덮는다`() {
        // 실측: 목록을 내리면 광고가 y 16~278로 올라온다. 상태 표시줄 높이는 기기마다 다르다(여기서는 84px).
        val scrolled = Rect(0, 16, 1080, 278)
        val statusBar = Rect(0, 0, 1080, 84)
        assertEquals(listOf(Rect(0, 84, 1080, 278)), Occlusion.visibleParts(listOf(scrolled), listOf(statusBar)))
    }

    @Test
    fun `가운데를 지나는 알림은 위아래로 나눠 덮는다`() {
        val headsUp = Rect(24, 450, 1056, 600)
        assertEquals(
            listOf(
                Rect(0, 392, 1080, 450),
                Rect(0, 450, 24, 600),
                Rect(1056, 450, 1080, 600),
                Rect(0, 600, 1080, 654),
            ),
            Occlusion.visibleParts(listOf(ad), listOf(headsUp)),
        )
    }

    @Test
    fun `오른쪽에 걸친 PIP 창은 피해서 덮는다`() {
        val pip = Rect(600, 300, 1040, 550)
        assertEquals(
            listOf(
                Rect(0, 392, 600, 550),
                Rect(1040, 392, 1080, 550),
                Rect(0, 550, 1080, 654),
            ),
            Occlusion.visibleParts(listOf(ad), listOf(pip)),
        )
    }

    @Test
    fun `완전히 가려진 광고는 덮지 않는다`() {
        val shade = Rect(0, 0, 1080, 2340)
        assertEquals(emptyList<Rect>(), Occlusion.visibleParts(listOf(ad), listOf(shade)))
    }

    @Test
    fun `여러 창이 겹쳐도 남은 부분만 덮는다`() {
        val statusBar = Rect(0, 0, 1080, 420)
        val volume = Rect(900, 500, 1080, 2000)
        assertEquals(
            listOf(Rect(0, 420, 1080, 500), Rect(0, 500, 900, 654)),
            Occlusion.visibleParts(listOf(ad), listOf(statusBar, volume)),
        )
    }

    @Test
    fun `빼기는 겹친 부분 밖을 그대로 남긴다`() {
        assertEquals(listOf(ad), ad.subtract(Rect(0, 0, 1080, 392))) // 맞닿기만 하면 겹침이 아니다
        assertEquals(emptyList<Rect>(), ad.subtract(ad))
    }
}

class TrackStatsTest {
    @Test
    fun `갱신 간격과 건너뛴 거리를 잰다`() {
        val s = TrackStats()
        s.record(1000, 392)
        s.record(1100, 300) // 100ms 동안 92px
        s.record(1108, 290)
        s.record(1300, null) // 광고가 사라짐: 거리는 세지 않는다
        assertEquals(4, s.updates)
        assertEquals(92, s.maxJump)
        assertEquals(192L, s.maxGap)
        assertEquals("updates=4 span=300ms maxGap=192ms maxJump=92px", s.summary())
        s.reset()
        assertEquals(0, s.updates)
        assertEquals("updates=0 span=0ms maxGap=0ms maxJump=0px", s.summary())
    }
}
