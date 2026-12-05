package dev.fewergvg.symphotific.audio

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioMixerAttributes
import android.os.Build
import dev.fewergvg.symphotific.model.UsbAudioStatus

class UsbBitPerfectController(private val context: Context) {
    private val audioManager: AudioManager? =
        context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager

    fun probeAndApply(enableBitPerfect: Boolean, preferredSampleRate: Int? = null): UsbAudioStatus {
        val am = audioManager ?: return UsbAudioStatus(detail = "AudioManager unavailable")
        val outputs = am.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val usbDevice = outputs.firstOrNull { d ->
            d.type == AudioDeviceInfo.TYPE_USB_DEVICE ||
                d.type == AudioDeviceInfo.TYPE_USB_HEADSET
        } ?: outputs.firstOrNull { it.type == AudioDeviceInfo.TYPE_WIRED_HEADSET || it.type == AudioDeviceInfo.TYPE_WIRED_HEADPHONES }

        val usbConnected = usbDevice != null &&
            (usbDevice.type == AudioDeviceInfo.TYPE_USB_DEVICE ||
                usbDevice.type == AudioDeviceInfo.TYPE_USB_HEADSET)
        val deviceName = usbDevice?.productName?.toString()?.takeIf { it.isNotBlank() }
            ?: if (usbConnected) "USB Audio DAC" else "Phone / System Output"

        if (!usbConnected || Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            return UsbAudioStatus(
                usbConnected = usbConnected,
                deviceName = deviceName,
                bitPerfectSupported = false,
                bitPerfectActive = false,
                detail = if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    "USB Bit-Perfect requires Android 14+ (device running API ${Build.VERSION.SDK_INT})"
                } else {
                    "Connect a USB DAC for hardware bit-perfect output"
                },
            )
        }
        val activeUsbDevice = usbDevice

        val mediaAttrs = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
            .build()

        val supported = runCatching { am.getSupportedMixerAttributes(activeUsbDevice) }.getOrNull().orEmpty()
        val bitPerfectAttrs = supported.filter {
            it.mixerBehavior == AudioMixerAttributes.MIXER_BEHAVIOR_BIT_PERFECT
        }

        if (bitPerfectAttrs.isEmpty()) {
            return UsbAudioStatus(
                usbConnected = true,
                deviceName = deviceName,
                bitPerfectSupported = false,
                bitPerfectActive = false,
                detail = "USB DAC connected — HAL did not advertise BIT_PERFECT mixer attributes",
            )
        }

        if (!enableBitPerfect) {
            runCatching { am.clearPreferredMixerAttributes(mediaAttrs, activeUsbDevice) }
            return UsbAudioStatus(
                usbConnected = true,
                deviceName = deviceName,
                bitPerfectSupported = true,
                bitPerfectActive = false,
                detail = "USB DAC bit-perfect disabled in Settings",
            )
        }

        val targetRate = preferredSampleRate ?: 48_000
        val chosen = bitPerfectAttrs.minByOrNull { attr ->
            val fmt = attr.format
            val rateDiff = kotlin.math.abs(fmt.sampleRate - targetRate)
            val depthBonus = when (fmt.encoding) {
                AudioFormat.ENCODING_PCM_32BIT -> 0
                AudioFormat.ENCODING_PCM_24BIT_PACKED -> 1
                AudioFormat.ENCODING_PCM_FLOAT -> 2
                else -> 3
            }
            rateDiff * 10 + depthBonus
        } ?: bitPerfectAttrs.first()

        val applied = runCatching {
            am.setPreferredMixerAttributes(mediaAttrs, activeUsbDevice, chosen)
        }.getOrDefault(false)

        val chosenRate = chosen.format.sampleRate.takeIf { it > 0 }
        return UsbAudioStatus(
            usbConnected = true,
            deviceName = deviceName,
            bitPerfectSupported = true,
            bitPerfectActive = applied,
            activeSampleRate = chosenRate,
            detail = if (applied) {
                "Android ${Build.VERSION.RELEASE} Bit-Perfect USB Mixer active" +
                    (chosenRate?.let { " @ ${it / 1000.0} kHz" } ?: "")
            } else {
                "USB DAC ready (${bitPerfectAttrs.size} bit-perfect profiles)"
            },
        )
    }
}
