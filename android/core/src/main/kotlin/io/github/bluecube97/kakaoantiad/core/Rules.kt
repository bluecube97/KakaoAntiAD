package io.github.bluecube97.kakaoantiad.core

/**
 * 카톡 화면에서 광고 칸을 알아보는 규칙.
 *
 * 기본값은 카톡 26.10.1(Android) 실측값이다(docs/ARCHITECTURE.md §6.2).
 * - 채팅 탭·친구 탭 비즈보드: 뷰 ID `talk_biz_board`, 1080×262px(420dpi에서 약 100dp), 화면 폭 전체.
 * - 비즈보드에는 접근성 문구 "이것은 광고입니다"가 붙어 있어, 뷰 ID가 바뀌어도 문구로 찾을 수 있다.
 */
data class Rules(
    val packageName: String = "com.kakao.talk",
    /** 이 뷰 ID를 가진 노드를 광고 칸으로 본다. */
    val adViewIds: List<String> = listOf("com.kakao.talk:id/talk_biz_board"),
    /** 텍스트나 접근성 설명이 이 문구와 정확히 같은 노드를 광고 칸으로 본다. */
    val adMarkers: List<String> = listOf("이것은 광고입니다"),
    /** 광고 칸은 창 폭의 이만큼 이상을 차지한다(작은 배지·버튼을 잘못 가리지 않기 위해). */
    val minWidthRatio: Double = 0.6,
    /** 광고 칸 높이 상한(dp). 이보다 크면 화면 구조가 바뀐 것으로 보고 가리지 않는다. */
    val maxHeightDp: Int = 200,
) {
    init {
        require(packageName.isNotBlank()) { "packageName이 비어 있습니다" }
        require(adViewIds.isNotEmpty() || adMarkers.isNotEmpty()) { "광고 칸을 알아볼 기준이 없습니다" }
        require((adViewIds + adMarkers).none { it.isBlank() }) { "빈 문자열 기준이 있습니다" }
        require(minWidthRatio in 0.0..1.0) { "minWidthRatio는 0~1이어야 합니다" }
        require(maxHeightDp > 0) { "maxHeightDp는 양수여야 합니다" }
    }
}
