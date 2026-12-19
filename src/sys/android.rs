//! Android's Wi-Fi multicast lock, held while a browse listens
//! (`WifiManager.createMulticastLock`, permission `CHANGE_WIFI_MULTICAST_STATE`).

use jni::JavaVM;
use jni::objects::{GlobalRef, JObject, JValue};

use crate::MdnsError;

pub struct MulticastLock {
    vm: JavaVM,
    lock: GlobalRef,
}

impl MulticastLock {
    pub fn acquire() -> Result<Self, MdnsError> {
        let failed =
            |error: jni::errors::Error| MdnsError::Failed(format!("multicast lock: {error}"));
        let context = ndk_context::android_context();
        // SAFETY: the process's Java VM, which NSH sets before an app's or a module's code runs.
        let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.map_err(failed)?;
        let lock = {
            let mut env = vm.attach_current_thread().map_err(failed)?;
            // SAFETY: the application context, a global reference NSH never deletes.
            let app = unsafe { JObject::from_raw(context.context().cast()) };
            let name = env.new_string("wifi").map_err(failed)?;
            let wifi = env
                .call_method(
                    &app,
                    "getSystemService",
                    "(Ljava/lang/String;)Ljava/lang/Object;",
                    &[JValue::Object(&name)],
                )
                .and_then(|value| value.l())
                .map_err(failed)?;
            if wifi.is_null() {
                return Err(MdnsError::Unsupported);
            }
            let tag = env.new_string("nsh-mdns").map_err(failed)?;
            let lock = env
                .call_method(
                    &wifi,
                    "createMulticastLock",
                    "(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;",
                    &[JValue::Object(&tag)],
                )
                .and_then(|value| value.l())
                .map_err(failed)?;
            env.call_method(&lock, "setReferenceCounted", "(Z)V", &[JValue::Bool(0)])
                .map_err(failed)?;
            env.call_method(&lock, "acquire", "()V", &[])
                .map_err(failed)?;
            env.new_global_ref(lock).map_err(failed)?
        };
        Ok(Self { vm, lock })
    }
}

impl Drop for MulticastLock {
    fn drop(&mut self) {
        if let Ok(mut env) = self.vm.attach_current_thread() {
            let _ = env.call_method(self.lock.as_obj(), "release", "()V", &[]);
        }
    }
}
