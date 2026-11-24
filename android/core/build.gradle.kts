// 카톡 화면에서 가릴 광고 칸을 고르는 순수 로직. Android 의존성 없이 JVM에서 테스트한다.
plugins {
    alias(libs.plugins.kotlin.jvm)
}

kotlin {
    jvmToolchain(17)
}

dependencies {
    testImplementation(libs.junit)
}
