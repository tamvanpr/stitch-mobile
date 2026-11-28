package com.stitch.app.data

import org.junit.Assert.assertEquals
import org.junit.Test

/** FR-04: natural order puts img2 before img10. */
class NaturalSortTest {

    @Test
    fun img2_before_img10() {
        val paths = listOf("img10.jpg", "img1.jpg", "img100.jpg", "img2.jpg")
        val sorted = paths.sortedBy { Session.naturalKey(it) }
        assertEquals(listOf("img1.jpg", "img2.jpg", "img10.jpg", "img100.jpg"), sorted)
    }
}
