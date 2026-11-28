package com.stitch.app.ui

import com.stitch.app.data.Session

/** Tiny ID/EN lookup (FR-13). Call as `tr("Indonesia" to "English")`. */
fun tr(text: Pair<String, String>): String =
    if (Session.settings.value.language == "en") text.second else text.first
