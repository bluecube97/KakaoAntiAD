package io.github.bluecube97.kakaoantiad.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

/** 카톡 26.10.1, Galaxy S23(1080×2340, 420dpi) 실측값으로 만든 테스트. */
class DetectTest {
    private val rules = Rules()
    private val window = Rect(0, 0, 1080, 2340)
    private val density = 2.625f

    private fun bizBoard(bounds: Rect, visible: Boolean = true) =
        Candidate("com.kakao.talk:id/talk_biz_board", null, null, bounds, visible)

    private fun marker(bounds: Rect) = Candidate(null, null, "이것은 광고입니다", bounds, true)

    @Test
    fun `채팅 탭 비즈보드는 뷰 ID와 문구로 두 번 잡혀도 하나로 가린다`() {
        val covers = Detect.covers(
            listOf(bizBoard(Rect(0, 392, 1080, 654)), marker(Rect(42, 392, 1038, 654))),
            rules, window, density,
        )
        assertEquals(listOf(Rect(0, 392, 1080, 654)), covers)
    }

    @Test
    fun `뷰 ID가 바뀌어도 문구로 찾는다`() {
        val covers = Detect.covers(listOf(marker(Rect(42, 392, 1038, 654))), rules, window, density)
        assertEquals(listOf(Rect(42, 392, 1038, 654)), covers)
    }

    @Test
    fun `일부만 보이게 스크롤된 광고는 보이는 부분을 가린다`() {
        // 목록을 내렸을 때 실측: 제목줄이 접히고 광고가 y 16~278로 올라온다.
        val covers = Detect.covers(listOf(bizBoard(Rect(0, 16, 1080, 278))), rules, window, density)
        assertEquals(listOf(Rect(0, 16, 1080, 278)), covers)
        // 거의 다 밀려 올라가 몇 px만 남아도 가린다.
        val sliver = Detect.covers(listOf(bizBoard(Rect(0, 0, 1080, 6))), rules, window, density)
        assertEquals(listOf(Rect(0, 0, 1080, 6)), sliver)
    }

    @Test
    fun `보이지 않는 노드는 가리지 않는다`() {
        val covers = Detect.covers(listOf(bizBoard(Rect(0, 392, 1080, 654), visible = false)), rules, window, density)
        assertEquals(emptyList<Rect>(), covers)
    }

    @Test
    fun `좁은 노드는 문구가 같아도 가리지 않는다`() {
        // 친구 탭의 작은 광고 배지(37px) 같은 것
        val covers = Detect.covers(listOf(marker(Rect(420, 807, 457, 844))), rules, window, density)
        assertEquals(emptyList<Rect>(), covers)
    }

    @Test
    fun `너무 큰 노드는 구조 변경으로 보고 가리지 않는다`() {
        // 200dp = 525px 초과
        val covers = Detect.covers(listOf(bizBoard(Rect(0, 376, 1080, 2067))), rules, window, density)
        assertEquals(emptyList<Rect>(), covers)
    }

    @Test
    fun `창 밖으로 나간 부분은 잘라 낸다`() {
        val covers = Detect.covers(listOf(bizBoard(Rect(-10, 2200, 1090, 2400))), rules, window, density)
        assertEquals(listOf(Rect(0, 2200, 1080, 2340)), covers)
    }

    @Test
    fun `다른 뷰 ID와 다른 문구는 무시한다`() {
        val covers = Detect.covers(
            listOf(
                Candidate("com.kakao.talk:id/recycler_view", null, null, Rect(0, 376, 1080, 2067), true),
                Candidate(null, "광고 정보", null, Rect(0, 400, 1080, 460), true),
                Candidate(null, null, "이것은 광고입니다만", Rect(0, 400, 1080, 460), true),
            ),
            rules, window, density,
        )
        assertEquals(emptyList<Rect>(), covers)
    }

    @Test
    fun `서로 떨어진 광고 칸은 따로 가린다`() {
        val covers = Detect.covers(
            listOf(bizBoard(Rect(0, 1200, 1080, 1462)), bizBoard(Rect(0, 392, 1080, 654))),
            rules, window, density,
        )
        assertEquals(listOf(Rect(0, 392, 1080, 654), Rect(0, 1200, 1080, 1462)), covers)
    }

    @Test
    fun `규칙 검증`() {
        assertThrows(IllegalArgumentException::class.java) { Rules(adViewIds = emptyList(), adMarkers = emptyList()) }
        assertThrows(IllegalArgumentException::class.java) { Rules(adMarkers = listOf(" ")) }
        assertThrows(IllegalArgumentException::class.java) { Rules(minWidthRatio = 1.5) }
    }
}
