package com.roy.android.ripple.widgets

import android.content.res.Resources
import kotlin.math.roundToInt

internal val Number.dpf get() = toFloat() * Resources.getSystem().displayMetrics.density
internal val Number.dpi get() = dpf.roundToInt()
