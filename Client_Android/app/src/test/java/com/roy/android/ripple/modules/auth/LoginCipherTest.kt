package com.roy.android.ripple.modules.auth

import com.roy.android.ripple.modules.connection.fixtureEndpoint
import javax.crypto.spec.SecretKeySpec
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LoginCipherTest {
  @Test
  fun onlyRememberedPasswordsCanBeRestoredForTheSameAccountAndAddress() {
    val key = SecretKeySpec(ByteArray(32) { 7 }, "AES")
    val cipher = LoginCipher(key, 8, fixtureEndpoint())
    val address = "person@example.test"
    val value = "Synthetic sample 🌊".toCharArray()
    val email = cipher.address(address)
    val secret = cipher.password(address, value)
    assertFalse(email.decodeToString().contains(address))
    assertNull(cipher.open(email, null).password)
    val restored = cipher.open(email, secret)
    assertEquals(address, restored.address)
    assertArrayEquals(value, restored.password)
    restored.clear()
    assertTrue(checkNotNull(restored.password).all { '\u0000' == it })
    assertTrue(runCatching { cipher.open(cipher.address("other@example.test"), secret) }.isFailure)
    assertTrue(runCatching { LoginCipher(key, 9, fixtureEndpoint()).open(email, secret) }.isFailure)
    secret[0] = (secret[0].toInt() xor 1).toByte()
    assertTrue(runCatching { cipher.open(email, secret) }.isFailure)
  }
}
