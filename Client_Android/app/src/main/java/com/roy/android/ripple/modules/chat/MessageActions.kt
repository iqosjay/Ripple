package com.roy.android.ripple.modules.chat

internal fun List<ChatMessage>.message(id: Long): ChatMessage? = getOrNull(binarySearchBy(id) { it.id })
