package com.roy.android.ripple.modules.chat.message

import org.commonmark.node.Block
import org.commonmark.node.BlockQuote
import org.commonmark.node.Code
import org.commonmark.node.Emphasis
import org.commonmark.node.FencedCodeBlock
import org.commonmark.node.HardLineBreak
import org.commonmark.node.Heading
import org.commonmark.node.HtmlBlock
import org.commonmark.node.HtmlInline
import org.commonmark.node.Image
import org.commonmark.node.IndentedCodeBlock
import org.commonmark.node.Link
import org.commonmark.node.LinkReferenceDefinition
import org.commonmark.node.ListBlock
import org.commonmark.node.ListItem
import org.commonmark.node.Node
import org.commonmark.node.OrderedList
import org.commonmark.node.SoftLineBreak
import org.commonmark.node.StrongEmphasis
import org.commonmark.node.Text
import org.commonmark.node.ThematicBreak
import org.commonmark.parser.Parser

// Parse only the answer. A heading or list on the first line must start a new Markdown document.
internal object BotMarkdown {
  enum class Style { LABEL, HEADING, BOLD, ITALIC, CODE, QUOTE, LIST, LINK, GAP }

  data class Run(val style: Style, val start: Int, val end: Int, val value: Int = 0)
  data class Body(val text: String, val runs: List<Run>)

  private val parser by lazy { Parser.builder().maxOpenBlockParsers(24).maxInlineNesting(24).build() }

  fun isAnswer(peer: Int, sender: Int, source: String): Boolean {
    return 1 == peer && 1 == sender && source.startsWith("【AI · ") && source.substringBefore('\n').endsWith('】') && '\n' in source
  }

  fun parse(source: String): Body {
    val label = source.substringBefore('\n')
    val content = source.substringAfter('\n', "")
    if (content.isNotBlank() && 16384 >= source.length) {
      try {
        return Writer().render(label, parser.parse(content))
      } catch (x: Throwable) {
        if (x !is RuntimeException) {
          throw x
        }
      }
    }
    return Body(source, emptyList())
  }

  private class Writer {
    private val text = StringBuilder()
    private val runs = ArrayList<Run>()

    fun render(label: String, document: Node): Body {
      text.append(label)
      mark(Style.LABEL, 0)
      text.append('\n')
      children(document)
      require(text.length > label.length + 1)
      return Body(text.toString(), runs)
    }

    private fun mark(style: Style, start: Int, value: Int = 0) {
      if (text.length > start) {
        require(1024 > runs.size)
        runs.add(Run(style, start, text.length, value))
      }
    }

    private fun children(parent: Node) {
      var item = (parent as? OrderedList)?.markerStartNumber ?: 1
      var child = parent.firstChild
      var separated = false
      while (null != child) {
        if (child !is LinkReferenceDefinition) {
          if (separated && child is Block) {
            text.append('\n')
            if (parent !is ListItem && (parent !is ListBlock || !parent.isTight)) {
              text.append('\n')
              mark(Style.GAP, text.lastIndex)
            }
          }
          if (child is ListItem) {
            val start = text.length
            text.append(if (parent is OrderedList) { "$item. " } else { "• " })
            ++item
            val width = text.length - start
            children(child)
            mark(Style.LIST, start, width)
          } else {
            write(child)
          }
          separated = true
          // Repeated reference links can expand a short input many times.
          require(32768 >= text.length)
        }
        child = child.next
      }
    }

    private fun write(node: Node) {
      val start = text.length
      when (node) {
        is Text                            -> text.append(node.literal)
        is SoftLineBreak, is HardLineBreak -> text.append('\n')
        is ThematicBreak                   -> text.append("─────")
        is HtmlInline                      -> text.append(node.literal)
        is HtmlBlock                       -> text.append(node.literal.trimEnd('\n'))
        is Code                            -> text.append(node.literal)
        is FencedCodeBlock                 -> text.append(node.literal.removeSuffix("\n"))
        is IndentedCodeBlock               -> text.append(node.literal.removeSuffix("\n"))
        else                               -> children(node)
      }
      when (node) {
        is Heading                                        -> mark(Style.HEADING, start, node.level)
        is StrongEmphasis                                 -> mark(Style.BOLD, start)
        is Emphasis                                       -> mark(Style.ITALIC, start)
        is BlockQuote                                     -> mark(Style.QUOTE, start)
        is Code, is FencedCodeBlock, is IndentedCodeBlock -> mark(Style.CODE, start)
        is Link                                           -> {
          // Expose the destination for copying without launching a browser or fetching images.
          val address = node.destination
          if (address.startsWith("https://", true) || address.startsWith("http://", true)) {
            if (text.length == start) {
              text.append(address)
            } else if (address != text.substring(start)) {
              text.append(" (").append(address).append(')')
            }
            mark(Style.LINK, start)
          }
        }
        is Image                                          -> if (text.length == start) {
          text.append('▧')
        }
      }
    }
  }
}
