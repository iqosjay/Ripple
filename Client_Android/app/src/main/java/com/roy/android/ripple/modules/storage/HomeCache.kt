package com.roy.android.ripple.modules.storage

import com.roy.android.ripple.core.ContactReply
import com.roy.android.ripple.core.DirectReply
import com.roy.android.ripple.core.RippleClient
import com.roy.android.ripple.core.sqlite.SQLiteDatabase
import com.roy.android.ripple.modules.chat.message.ChatMessage
import com.roy.android.ripple.modules.group.GroupThread
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.nio.ByteBuffer
import java.security.MessageDigest

// Keep home previews lightweight. Full records and receipt state live in the message cache.
internal class HomeSnapshot(
  val self: RippleClient.Profile?,
  val contacts: List<ContactReply.Contact>,
  val dialogs: Map<Int, DirectReply.Dialog>,
  val groups: Map<Int, GroupThread>
) {
  fun without(deleted: Map<Int, Set<Long>>): HomeSnapshot {
    if (deleted.isEmpty()) {
      return this
    }
    var next: MutableMap<Int, DirectReply.Dialog>? = null
    for ((peer, dialog) in dialogs) {
      val id = dialog.last?.id ?: continue
      if (id in deleted[peer].orEmpty()) {
        if (null == next) {
          next = dialogs.toMutableMap()
        }
        next[peer] = DirectReply.Dialog(peer, dialog.revision, dialog.unread, null)
      }
    }
    return if (null == next) { this } else { HomeSnapshot(self, contacts, next, groups) }
  }

  fun photos(): Map<Int, ByteArray> = buildMap {
    self?.takeIf { it.hasAvatar() }?.let { put(it.id, it.idAvatar) }
    for (contact in contacts) {
      if (!contact.pending && contact.profile.hasAvatar()) {
        put(contact.id, contact.profile.idAvatar)
      }
    }
    for (room in groups.values) {
      if (room.avatarId.isNotEmpty()) {
        put(-room.id, room.avatarId)
      }
    }
  }

  fun encode(): ByteArray {
    val buffer = ByteArrayOutputStream()
    DataOutputStream(buffer).use { out ->
      out.writeByte(FORMAT)
      out.writeBoolean(null != self)
      self?.let { out.profile(it) }
      val friends = contacts.filterNot { it.pending }
      out.writeInt(friends.size)
      for (contact in friends) {
        out.profile(contact.profile)
        out.writeUTF(contact.remark)
        val item = dialogs[contact.id]
        out.writeBoolean(null != item)
        if (null != item) {
          out.writeLong(item.revision)
          out.writeInt(item.unread)
          out.message(item.last)
        }
      }
      out.writeInt(groups.size)
      for (room in groups.values) {
        out.writeInt(room.id)
        out.writeInt(room.owner)
        out.writeUTF(room.name)
        out.writeBoolean(room.muted)
        out.writeUTF(room.description)
        out.writeInt(room.unread)
        out.writeInt(room.policy.ordinal)
        out.binary(room.avatarId)
        out.message(room.recent ?: room.messages.lastOrNull())
      }
    }
    return buffer.toByteArray()
  }

  companion object {
    // Old display snapshots are disposable. Reject the old record layout before reading any rows.
    const val FORMAT = 6

    fun decode(bytes: ByteArray): HomeSnapshot = DataInputStream(ByteArrayInputStream(bytes)).use { input ->
      require(FORMAT == input.readUnsignedByte())
      val self = if (input.readBoolean()) { input.profile() } else { null }
      val dialogs = mutableMapOf<Int, DirectReply.Dialog>()
      val contacts = mutableListOf<ContactReply.Contact>()
      repeat(input.count()) {
        val profile = input.profile()
        contacts.add(ContactReply.Contact(0L, profile, false, false, input.readUTF()))
        if (input.readBoolean()) {
          dialogs[profile.id] = DirectReply.Dialog(profile.id, input.readLong(), input.readInt(), input.message())
        }
      }
      val groups = mutableMapOf<Int, GroupThread>()
      repeat(input.count()) {
        val id = input.readInt()
        require(0 < id)
        groups[id] = GroupThread(
          id, input.readInt(), input.readUTF(), muted = input.readBoolean(), description = input.readUTF(),
          unread = input.readInt(), policy = com.roy.android.ripple.modules.group.GroupJoinPolicy.entries[input.readInt()],
          avatarId = input.binary(), recent = input.message()
        )
      }
      require(0 == input.available())
      HomeSnapshot(self, contacts, dialogs, groups)
    }

    private fun DataInputStream.count() = readInt().also { require(it in 0..100_000) }

    private fun DataOutputStream.profile(value: RippleClient.Profile) {
      writeInt(value.id)
      writeUTF(value.nickname)
      writeLong(value.revision)
      binary(value.idAvatar)
      binary(value.sha256)
      writeInt(value.sizeBytes)
      writeUTF(value.bio)
      writeUTF(value.gender)
    }

    private fun DataInputStream.profile(): RippleClient.Profile {
      val id = readInt()
      require(0 < id)
      return RippleClient.Profile(id, readUTF().toByteArray(), readLong(), binary(), binary(), readInt(), readUTF().toByteArray(), readUTF().toByteArray())
    }
  }
}

internal fun DataOutputStream.message(value: ChatMessage?, complete: Boolean = false) {
  writeBoolean(null != value)
  if (null != value) {
    writeLong(value.id)
    writeLong(value.time)
    writeInt(value.sender)
    writeUTF(value.text)
    writeUTF(value.mimeType)
    writeInt(value.width)
    writeInt(value.height)
    writeLong(value.durationMs)
    writeLong(value.sizeBytes)
    binary(value.idFile)
    binary(value.sha256)
    writeBoolean(value.isRead)
    writeInt(value.readCount)
    writeInt(value.recipients)
    writeInt(value.callKind)
    writeInt(value.callResult)
    writeByte(value.messageIssue)
    if (complete) {
      writeBoolean(value.delivered)
      val id = value.clientId
      binary(if (null == id) { byteArrayOf() } else {
        ByteBuffer.allocate(16).putLong(id.mostSignificantBits).putLong(id.leastSignificantBits).array()
      })
    }
  }
}

internal fun DataInputStream.message(complete: Boolean = false): ChatMessage? {
  if (!readBoolean()) {
    return null
  }
  val id = readLong()
  val time = readLong()
  val sender = readInt()
  val text = readUTF().toByteArray()
  val mime = readUTF().toByteArray()
  val width = readInt()
  val height = readInt()
  val duration = readLong()
  val size = readLong()
  val file = binary()
  val digest = binary()
  val read = readBoolean()
  val count = readInt()
  val recipients = readInt()
  val callKind = readInt()
  val callResult = readInt()
  val issue = readUnsignedByte()
  require(issue in 0..ChatMessage.INVALID_MESSAGE)
  return ChatMessage(
    id, time, sender, text, mime, width, height, duration, size, file, digest, read,
    complete && readBoolean(), if (complete) { binary().takeIf { it.isNotEmpty() } } else { null }, count, recipients, callKind, callResult, issue
  )
}

private fun DataOutputStream.binary(value: ByteArray) {
  require(255 >= value.size)
  writeByte(value.size)
  write(value)
}

private fun DataInputStream.binary() = ByteArray(readUnsignedByte()).also { readFully(it) }

// Owned by the history executor. Row zero stores the list, signed rows store independently replaceable JPEGs.
internal class HomeCache(private val db: SQLiteDatabase, private val cipher: StorageCipher) {
  private var digest: ByteArray? = null
  private var versions = mutableMapOf<Int, ByteArray>()

  init {
    db.execute("CREATE TABLE IF NOT EXISTS home(item INTEGER PRIMARY KEY, sealed BLOB NOT NULL) STRICT")
  }

  private fun read(id: Int): ByteArray? {
    val max = if (0 == id) { 32 * 1024 * 1024 } else { RippleClient.MAX_AVATAR_BYTES + 512 }
    return db.query("SELECT sealed FROM home WHERE item=? AND length(sealed)<=?", arrayOf(id.toLong(), max.toLong())) {
      cipher.open(requireNotNull(it.getBlob(0)), id.toLong())
    }.firstOrNull()
  }

  private fun write(id: Int, bytes: ByteArray) {
    db.execute("INSERT OR REPLACE INTO home VALUES(?, ?)", id.toLong(), cipher.seal(bytes, id.toLong()))
  }

  fun load(): HomeSnapshot? {
    val bytes = read(0) ?: return null
    if (HomeSnapshot.FORMAT != bytes.firstOrNull()?.toInt()) {
      return null
    }
    val snapshot = HomeSnapshot.decode(bytes)
    digest = MessageDigest.getInstance("SHA-256").digest(bytes)
    versions = snapshot.photos().toMutableMap()
    return snapshot
  }

  fun save(snapshot: HomeSnapshot) {
    val bytes = snapshot.encode()
    val next = MessageDigest.getInstance("SHA-256").digest(bytes)
    if (next.contentEquals(digest)) {
      return
    }
    val keep = snapshot.photos()
    db.transaction {
      write(0, bytes)
      for (id in db.query("SELECT item FROM home WHERE item<>0") { it.getInt64(0).toInt() }) {
        if (id !in keep || !keep[id].contentEquals(versions[id])) {
          db.execute("DELETE FROM home WHERE item=?", id.toLong())
        }
      }
    }
    versions = keep.toMutableMap()
    digest = next
  }

  fun forgetLast(peer: Int, message: Long, through: Boolean = false) {
    val snapshot = load() ?: return
    val dialog = snapshot.dialogs[peer] ?: return
    if (through && (dialog.last?.id ?: 0L) <= message) {
      save(HomeSnapshot(snapshot.self, snapshot.contacts, snapshot.dialogs - peer, snapshot.groups))
    } else if (message == dialog.last?.id) {
      val replacement = DirectReply.Dialog(peer, dialog.revision, dialog.unread, null)
      save(HomeSnapshot(snapshot.self, snapshot.contacts, snapshot.dialogs + (peer to replacement), snapshot.groups))
    }
  }

  // Called inside the deletion transaction. Loading once also covers a whole history clear.
  fun removeDeleted(deleted: Map<Int, Set<Long>>) {
    val before = try {
      load() ?: return
    } catch (x: Throwable) {
      // A corrupt disposable summary must not strand a valid withdrawal or its device cursor.
      db.execute("DELETE FROM home WHERE item=0")
      digest = null
      return
    }
    val after = before.without(deleted)
    if (before !== after) {
      write(0, after.encode())
      digest = null
    }
  }

  fun cleared(kinds: Set<CacheKind>) {
    if (CacheKind.IMAGE in kinds) {
      versions.clear()
    }
    // Keep the digest so a routine sync cannot immediately recreate an identical cleared snapshot.
  }

  // The encrypted summary is one row. Discard it together with the affected user photos.
  fun invalidateProfiles(id: Int?) {
    db.transaction {
      if (null == id) {
        db.execute("DELETE FROM home WHERE item>=0")
      } else {
        db.execute("DELETE FROM home WHERE item=0 OR item=?", id.toLong())
      }
    }
    digest = null
    versions.keys.removeAll { 0 < it && (null == id || id == it) }
  }

  fun savePhoto(id: Int, version: ByteArray, jpeg: ByteArray) {
    require(0 != id && version.isNotEmpty() && jpeg.size in 1..RippleClient.MAX_AVATAR_BYTES)
    val buffer = ByteArrayOutputStream()
    DataOutputStream(buffer).use {
      it.binary(version)
      it.write(jpeg)
    }
    write(id, buffer.toByteArray())
    versions[id] = version
  }

  fun photo(id: Int, version: ByteArray): ByteArray? {
    if (0 == id || version.isEmpty()) {
      return null
    }
    val bytes = read(id) ?: return null
    return DataInputStream(ByteArrayInputStream(bytes)).use {
      if (version.contentEquals(it.binary())) { it.readBytes() } else { null }
    }
  }
}
