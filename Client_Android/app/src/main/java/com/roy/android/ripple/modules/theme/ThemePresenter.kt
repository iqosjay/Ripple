package com.roy.android.ripple.modules.theme

import android.content.Context
import android.graphics.Color
import com.roy.android.ripple.R
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.util.UUID

internal data class ThemeChoice(val name: String, val primary: Int, val accent: Int, val id: String? = null, val automatic: Boolean = true)

internal class ThemePresenter {
  // Primary colors and paired Material accents follow Reader's curated swatches.
  fun presets(context: Context) = listOf(
    ThemeChoice(context.getString(R.string.theme_snow), Color.WHITE, 0xFFDD2C00.toInt()),
    ThemeChoice(context.getString(R.string.theme_cinnabar), 0xFFD32F2F.toInt(), 0xFF00897B.toInt()),
    ThemeChoice(context.getString(R.string.theme_sakura), 0xFFEC407A.toInt(), 0xFF3F51B5.toInt()),
    ThemeChoice(context.getString(R.string.theme_violet), 0xFF8E24AA.toInt(), 0xFF009688.toInt()),
    ThemeChoice(context.getString(R.string.theme_indigo), 0xFF3F51B5.toInt(), 0xFFF50057.toInt()),
    ThemeChoice(context.getString(R.string.theme_sky), 0xFF1976D2.toInt(), 0xFFFF5722.toInt()),
    ThemeChoice(context.getString(R.string.theme_celadon), 0xFF00897B.toInt(), 0xFFF57C00.toInt()),
    ThemeChoice(context.getString(R.string.theme_bamboo), 0xFF43A047.toInt(), 0xFF673AB7.toInt()),
    ThemeChoice(context.getString(R.string.theme_amber), 0xFFFFB300.toInt(), 0xFF1976D2.toInt()),
    ThemeChoice(context.getString(R.string.theme_sunset), 0xFFF4511E.toInt(), 0xFF00838F.toInt()),
    ThemeChoice(context.getString(R.string.theme_coffee), 0xFF795548.toInt(), 0xFF00796B.toInt()),
    ThemeChoice(context.getString(R.string.theme_ink), 0xFF212121.toInt(), 0xFF1E88E5.toInt())
  )

  fun choices(context: Context): List<ThemeChoice> {
    val entries = context.appearancePreferences().getString("themes", null) ?: return presets(context)
    val rows = try {
      JSONArray(entries)
    } catch (x: Throwable) {
      if (x !is JSONException) {
        throw x
      }
      return presets(context)
    }
    return buildList {
      addAll(presets(context))
      for (index in 0 until rows.length()) {
        rows.optJSONObject(index)?.run {
          val name = optString("name")
          val id = optString("id")
          if (name.isNotBlank() && id.isNotBlank()) {
            add(ThemeChoice(name, optInt("primary") or Color.BLACK, optInt("accent") or Color.BLACK, id, optBoolean("automatic")))
          }
        }
      }
    }
  }

  fun selected(context: Context, choices: List<ThemeChoice>): ThemeChoice {
    val primary = context.palette().primary
    val id = context.appearancePreferences().getString("theme_id", null)
    return choices.firstOrNull { id == it.id && primary == it.primary } ?: choices.first()
  }

  fun draft(context: Context, id: String?): ThemeChoice {
    val all = choices(context)
    if (null != id) {
      all.firstOrNull { id == it.id }?.let { return it }
    }
    val names = all.mapTo(hashSetOf()) { it.name }
    val name = generateSequence(1) { it + 1 }.map { context.getString(R.string.theme_number, it) }.first { it !in names }
    return selected(context, all).copy(id = UUID.randomUUID().toString(), name = name)
  }

  fun select(context: Context, choice: ThemeChoice, saved: List<ThemeChoice>? = null) {
    context.appearancePreferences().edit().apply {
      this.putString("theme_id", choice.id)
      this.putInt("primary", choice.primary)
      this.putInt("accent", choice.accent)
      if (null != saved) {
        val rows = JSONArray()
        for (entry in saved) {
          if (null != entry.id) {
            rows.put(JSONObject().put("id", entry.id).put("name", entry.name).put("primary", entry.primary)
              .put("accent", entry.accent).put("automatic", entry.automatic))
          }
        }
        this.putString("themes", rows.toString())
      }
      this.apply()
    }
  }

  fun remove(context: Context, choice: ThemeChoice) {
    val all = choices(context)
    val current = selected(context, all)
    select(context, if (current.id == choice.id) { all.first() } else { current }, all.filterNot { choice.id == it.id })
  }

  fun save(context: Context, choice: ThemeChoice) {
    val all = choices(context)
    val updated = if (all.any { choice.id == it.id }) {
      all.map { if (choice.id == it.id) { choice } else { it } }
    } else {
      listOf(choice) + all
    }
    select(context, choice, updated)
  }
}
