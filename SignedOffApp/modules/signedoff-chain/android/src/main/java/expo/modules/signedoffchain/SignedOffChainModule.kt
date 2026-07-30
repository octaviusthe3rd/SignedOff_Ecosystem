package com.signedoff.app

import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class ChainModule : Module() {
    companion object {
        init {
            System.loadLibrary("signedoff_chain")
        }
    }

    private external fun nativeHandleCommand(json: String): String
    private external fun nativeSetBasePath(path: String)

    private var basePathSet = false

    override fun definition() = ModuleDefinition {
        Name("SignedOffChain")

        Function("handleCommand") { json: String ->
            // first command: tell the chain where this app's private files live,
            // so the wallet + CAS persist across restarts
            if (!basePathSet) {
                val base = appContext.reactContext?.filesDir?.absolutePath ?: ""
                if (base.isNotEmpty()) {
                    nativeSetBasePath(base)
                }
                basePathSet = true
            }
            nativeHandleCommand(json)
        }
    }
}