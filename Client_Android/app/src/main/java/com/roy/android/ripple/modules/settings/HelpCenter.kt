package com.roy.android.ripple.modules.settings

import com.roy.android.ripple.R

internal object HelpCenter {
  data class Topic(val question: Int, val answer: Int)

  val title = R.string.settings_help
  val summary = R.string.settings_help_summary

  // Resolve text when binding so an in-app language change also updates open help activities.
  val topics = listOf(
    Topic(R.string.help_offline_question, R.string.help_offline_answer),
    Topic(R.string.help_e2ee_question, R.string.help_e2ee_answer),
    Topic(R.string.help_restore_question, R.string.help_restore_answer),
    Topic(R.string.help_sign_in_question, R.string.help_sign_in_answer),
    Topic(R.string.help_status_question, R.string.help_status_answer),
    Topic(R.string.help_receipts_question, R.string.help_receipts_answer),
    Topic(R.string.help_group_question, R.string.help_group_answer),
    Topic(R.string.help_delete_question, R.string.help_delete_answer),
    Topic(R.string.help_privacy_question, R.string.help_privacy_answer)
  )
}
