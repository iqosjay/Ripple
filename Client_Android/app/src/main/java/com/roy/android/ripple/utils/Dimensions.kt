package com.roy.android.ripple.utils

import android.content.Context
import android.content.res.Resources
import kotlin.math.roundToInt

internal val Number.dpf get() = toFloat() * Resources.getSystem().displayMetrics.density
internal val Number.dpi get() = dpf.roundToInt()

// Use the view's own density for windows on another display or with a configuration override.
internal fun Context.dp(value: Int) = (value * resources.displayMetrics.density).roundToInt()
