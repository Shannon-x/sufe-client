package com.xboard.client.ui

import android.app.Application
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import com.xboard.client.core.ConnectStage
import com.xboard.client.core.ConnectionState
import com.xboard.client.core.TunnelMode
import com.xboard.client.ui.components.LabeledTextField
import com.xboard.client.ui.screens.ConnectionToggle
import com.xboard.client.ui.screens.StatusCaption
import com.xboard.client.ui.theme.XboardTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "en-rUS", application = Application::class)
class ConnectionControlsTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun connectionButtonReflectsStateAndOnlyInvokesAvailableAction() {
        val state = mutableStateOf<ConnectionState>(ConnectionState.Disconnected)
        var starts = 0
        var stops = 0
        compose.setContent {
            XboardTheme { ConnectionToggle(state.value, { starts++ }, { stops++ }) }
        }

        compose.onNodeWithText("Connect").assertIsEnabled().performClick()
        compose.runOnIdle {
            assertEquals(1, starts)
            state.value = ConnectionState.Connecting(ConnectStage.FETCHING, TunnelMode.TUN)
        }
        compose.onNodeWithText("Connecting…").assertIsNotEnabled()
        compose.runOnIdle { state.value = ConnectionState.Connected("now", TunnelMode.TUN, 7890u) }
        compose.onNodeWithText("Disconnect").assertIsEnabled().performClick()
        compose.runOnIdle {
            assertEquals(1, starts)
            assertEquals(1, stops)
        }
    }

    @Test
    fun disconnectedScreenDisplaysPermissionError() {
        compose.setContent { XboardTheme { StatusCaption(ConnectionState.Disconnected, "VPN permission denied") } }
        compose.onNodeWithText("VPN permission denied", substring = true).assertExists()
    }

    @Test
    fun passwordVisibilityButtonAnnouncesItsNextAction() {
        compose.setContent { XboardTheme { LabeledTextField("Password", "example", {}, isPassword = true) } }
        compose.onNodeWithContentDescription("Show password").performClick()
        compose.onNodeWithContentDescription("Hide password").performClick()
        compose.onNodeWithContentDescription("Show password").assertExists()
    }
}
