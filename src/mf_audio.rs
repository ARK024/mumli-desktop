//! فك ترميز ملفات الصوت والفيديو عبر **Windows Media Foundation** المدمج في ويندوز
//! (`mfplat.dll` + `mfreadwrite.dll` + `ole32.dll`) — صفر برامج خارجية وصفر تبعيات!
//!
//! يدعم أصليًا: MP3 · M4A · AAC · WMA · FLAC · WAV · MP4 · MOV · WMV · 3GP.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;

    const COINIT_MULTITHREADED: u32 = 0;
    const MF_VERSION: u32 = 0x0002_0070;
    const MFSTARTUP_NOSOCKET: u32 = 1;
    const MF_SOURCE_READER_ALL_STREAMS: u32 = 0xFFFF_FFFE;
    const MF_SOURCE_READER_FIRST_AUDIO_STREAM: u32 = 0xFFFF_FFFD;
    const MF_SOURCE_READERF_ENDOFSTREAM: u32 = 0x0000_0002;
    const MF_SOURCE_READERF_ERROR: u32 = 0x0000_0001;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Guid([u8; 16]);

    // MF_MT_MAJOR_TYPE {48eba18e-f8c9-4687-bf11-0a74c9f96a8f}
    const MF_MT_MAJOR_TYPE: Guid = Guid([
        0x8e, 0xa1, 0xeb, 0x48, 0xc9, 0xf8, 0x87, 0x46, 0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a,
        0x8f,
    ]);
    // MF_MT_SUBTYPE {f7e34c9a-42e8-4714-b74b-cb29d72c35e5}
    const MF_MT_SUBTYPE: Guid = Guid([
        0x9a, 0x4c, 0xe3, 0xf7, 0xe8, 0x42, 0x14, 0x47, 0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35,
        0xe5,
    ]);
    // MFMediaType_Audio {73647561-0000-0010-8000-00aa00389b71}
    const MF_MEDIA_TYPE_AUDIO: Guid = Guid([
        0x61, 0x75, 0x64, 0x73, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b,
        0x71,
    ]);
    // MFAudioFormat_PCM {00000001-0000-0010-8000-00aa00389b71}
    const MF_AUDIO_FORMAT_PCM: Guid = Guid([
        0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b,
        0x71,
    ]);
    // MFAudioFormat_Float {00000003-0000-0010-8000-00aa00389b71}
    const MF_AUDIO_FORMAT_FLOAT: Guid = Guid([
        0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b,
        0x71,
    ]);
    // MF_MT_AUDIO_NUM_CHANNELS {37e48bf5-645e-4c5b-89de-ada9e29b696a}
    const MF_MT_AUDIO_NUM_CHANNELS: Guid = Guid([
        0xf5, 0x8b, 0xe4, 0x37, 0x5e, 0x64, 0x5b, 0x4c, 0x89, 0xde, 0xad, 0xa9, 0xe2, 0x9b, 0x69,
        0x6a,
    ]);
    // MF_MT_AUDIO_SAMPLES_PER_SECOND {5faeeae7-0290-4c31-9e8a-c534f68d9dba}
    const MF_MT_AUDIO_SAMPLES_PER_SECOND: Guid = Guid([
        0xe7, 0xea, 0xae, 0x5f, 0x90, 0x02, 0x31, 0x4c, 0x9e, 0x8a, 0xc5, 0x34, 0xf6, 0x8d, 0x9d,
        0xba,
    ]);
    // MF_MT_AUDIO_BITS_PER_SAMPLE {f2deb57f-40fa-4764-aa33-ed4f2d1ff669}
    const MF_MT_AUDIO_BITS_PER_SAMPLE: Guid = Guid([
        0x7f, 0xb5, 0xde, 0xf2, 0xfa, 0x40, 0x64, 0x47, 0xaa, 0x33, 0xed, 0x4f, 0x2d, 0x1f, 0xf6,
        0x69,
    ]);

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
    }

    #[link(name = "mfplat")]
    unsafe extern "system" {
        fn MFStartup(version: u32, flags: u32) -> i32;
        fn MFShutdown() -> i32;
        fn MFCreateMediaType(pp_type: *mut *mut c_void) -> i32;
    }

    #[link(name = "mfreadwrite")]
    unsafe extern "system" {
        fn MFCreateSourceReaderFromURL(
            url: *const u16,
            attrs: *mut c_void,
            pp_reader: *mut *mut c_void,
        ) -> i32;
    }

    struct ComPtr(*mut c_void);

    impl ComPtr {
        #[inline]
        unsafe fn vtable_fn(&self, idx: usize) -> *const c_void {
            unsafe {
                let vt = *(self.0 as *const *const *const c_void);
                *vt.add(idx)
            }
        }
    }

    impl Drop for ComPtr {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    type FnRelease = unsafe extern "system" fn(*mut c_void) -> u32;
                    let f: FnRelease = std::mem::transmute(self.vtable_fn(2));
                    f(self.0);
                }
                self.0 = ptr::null_mut();
            }
        }
    }

    struct MfGuard {
        com_inited: bool,
        mf_started: bool,
    }

    impl Drop for MfGuard {
        fn drop(&mut self) {
            unsafe {
                if self.mf_started {
                    MFShutdown();
                }
                if self.com_inited {
                    CoUninitialize();
                }
            }
        }
    }

    unsafe fn attrs_set_guid(obj: &ComPtr, key: &Guid, val: &Guid) -> i32 {
        unsafe {
            type FnSetGuid = unsafe extern "system" fn(*mut c_void, *const Guid, *const Guid) -> i32;
            let f: FnSetGuid = std::mem::transmute(obj.vtable_fn(24));
            f(obj.0, key, val)
        }
    }

    unsafe fn attrs_set_u32(obj: &ComPtr, key: &Guid, val: u32) -> i32 {
        unsafe {
            type FnSetU32 = unsafe extern "system" fn(*mut c_void, *const Guid, u32) -> i32;
            let f: FnSetU32 = std::mem::transmute(obj.vtable_fn(21));
            f(obj.0, key, val)
        }
    }

    unsafe fn attrs_get_u32(obj: &ComPtr, key: &Guid) -> Option<u32> {
        unsafe {
            type FnGetU32 = unsafe extern "system" fn(*mut c_void, *const Guid, *mut u32) -> i32;
            let f: FnGetU32 = std::mem::transmute(obj.vtable_fn(7));
            let mut v = 0u32;
            if f(obj.0, key, &mut v) >= 0 {
                Some(v)
            } else {
                None
            }
        }
    }

    unsafe fn attrs_get_guid(obj: &ComPtr, key: &Guid) -> Option<Guid> {
        unsafe {
            type FnGetGuid = unsafe extern "system" fn(*mut c_void, *const Guid, *mut Guid) -> i32;
            let f: FnGetGuid = std::mem::transmute(obj.vtable_fn(10));
            let mut v = Guid([0u8; 16]);
            if f(obj.0, key, &mut v) >= 0 {
                Some(v)
            } else {
                None
            }
        }
    }

    pub fn decode_with_mf(path: &Path) -> Result<Vec<f32>, String> {
        unsafe {
            let hr_co = CoInitializeEx(ptr::null_mut(), COINIT_MULTITHREADED);
            let com_inited = hr_co == 0 || hr_co == 1; // S_OK or S_FALSE
            let hr_mf = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET);
            if hr_mf < 0 {
                if com_inited {
                    CoUninitialize();
                }
                return Err(format!("فشل تشغيل Windows Media Foundation (HRESULT 0x{:08X}).", hr_mf as u32));
            }
            let _guard = MfGuard {
                com_inited,
                mf_started: true,
            };

            let wide_url: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let mut reader_ptr: *mut c_void = ptr::null_mut();
            let hr = MFCreateSourceReaderFromURL(wide_url.as_ptr(), ptr::null_mut(), &mut reader_ptr);
            if hr < 0 || reader_ptr.is_null() {
                return Err(format!(
                    "تعذّر فتح الملف عبر Windows Media Foundation (HRESULT 0x{:08X}).",
                    hr as u32
                ));
            }
            let reader = ComPtr(reader_ptr);

            type FnSetStreamSel = unsafe extern "system" fn(*mut c_void, u32, i32) -> i32;
            let set_sel: FnSetStreamSel = std::mem::transmute(reader.vtable_fn(4));
            let _ = set_sel(reader.0, MF_SOURCE_READER_ALL_STREAMS, 0);
            let hr_sel = set_sel(reader.0, MF_SOURCE_READER_FIRST_AUDIO_STREAM, 1);
            if hr_sel < 0 {
                return Err("لا يوجد مسار صوتي داخل هذا الملف.".into());
            }

            // طلب إخراج PCM 16-bit (أو Float32 كبديل) — Media Foundation يحوّل تلقائيًا
            type FnSetCurType = unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut c_void) -> i32;
            let set_type: FnSetCurType = std::mem::transmute(reader.vtable_fn(7));

            let mut configured = false;
            for (subtype, bits, try_16k_mono) in [
                (MF_AUDIO_FORMAT_PCM, 16u32, true),
                (MF_AUDIO_FORMAT_PCM, 16u32, false),
                (MF_AUDIO_FORMAT_FLOAT, 32u32, false),
            ] {
                let mut mt_ptr: *mut c_void = ptr::null_mut();
                if MFCreateMediaType(&mut mt_ptr) < 0 || mt_ptr.is_null() {
                    continue;
                }
                let mt = ComPtr(mt_ptr);
                attrs_set_guid(&mt, &MF_MT_MAJOR_TYPE, &MF_MEDIA_TYPE_AUDIO);
                attrs_set_guid(&mt, &MF_MT_SUBTYPE, &subtype);
                if try_16k_mono {
                    attrs_set_u32(&mt, &MF_MT_AUDIO_NUM_CHANNELS, 1);
                    attrs_set_u32(&mt, &MF_MT_AUDIO_SAMPLES_PER_SECOND, crate::audio::SAMPLE_RATE);
                    attrs_set_u32(&mt, &MF_MT_AUDIO_BITS_PER_SAMPLE, bits);
                }
                if set_type(reader.0, MF_SOURCE_READER_FIRST_AUDIO_STREAM, ptr::null_mut(), mt.0) >= 0 {
                    configured = true;
                    break;
                }
            }
            if !configured {
                return Err("تعذّر تهيئة محوّل الصوت في Windows Media Foundation لهذه الصيغة.".into());
            }

            // قراءة التنسيق الفعلي بعد المفاوضة
            type FnGetCurType = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
            let get_type: FnGetCurType = std::mem::transmute(reader.vtable_fn(6));
            let mut out_mt_ptr: *mut c_void = ptr::null_mut();
            let hr_mt = get_type(reader.0, MF_SOURCE_READER_FIRST_AUDIO_STREAM, &mut out_mt_ptr);
            if hr_mt < 0 || out_mt_ptr.is_null() {
                return Err("تعذّر قراءة خصائص الصوت من الملف.".into());
            }
            let out_mt = ComPtr(out_mt_ptr);
            let ch = attrs_get_u32(&out_mt, &MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(1).max(1) as usize;
            let rate = attrs_get_u32(&out_mt, &MF_MT_AUDIO_SAMPLES_PER_SECOND)
                .unwrap_or(crate::audio::SAMPLE_RATE)
                .max(1);
            let bits = attrs_get_u32(&out_mt, &MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(16);
            let is_float = attrs_get_guid(&out_mt, &MF_MT_SUBTYPE) == Some(MF_AUDIO_FORMAT_FLOAT);

            type FnReadSample = unsafe extern "system" fn(
                *mut c_void,
                u32,
                u32,
                *mut u32,
                *mut u32,
                *mut i64,
                *mut *mut c_void,
            ) -> i32;
            let read_sample: FnReadSample = std::mem::transmute(reader.vtable_fn(9));

            let mut mono = Vec::<f32>::new();
            loop {
                let mut stream_idx = 0u32;
                let mut flags = 0u32;
                let mut ts = 0i64;
                let mut sample_ptr: *mut c_void = ptr::null_mut();
                let hr_r = read_sample(
                    reader.0,
                    MF_SOURCE_READER_FIRST_AUDIO_STREAM,
                    0,
                    &mut stream_idx,
                    &mut flags,
                    &mut ts,
                    &mut sample_ptr,
                );
                if hr_r < 0 {
                    return Err(format!(
                        "خطأ أثناء قراءة الصوت من الملف (HRESULT 0x{:08X}).",
                        hr_r as u32
                    ));
                }
                if (flags & MF_SOURCE_READERF_ERROR) != 0 {
                    return Err("حدث خطأ أثناء فك ترميز الملف الصوتي.".into());
                }
                if !sample_ptr.is_null() {
                    let sample = ComPtr(sample_ptr);
                    type FnConvertBuf = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
                    let conv: FnConvertBuf = std::mem::transmute(sample.vtable_fn(41));
                    let mut buf_ptr: *mut c_void = ptr::null_mut();
                    if conv(sample.0, &mut buf_ptr) >= 0 && !buf_ptr.is_null() {
                        let buf = ComPtr(buf_ptr);
                        type FnLock = unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32, *mut u32) -> i32;
                        type FnUnlock = unsafe extern "system" fn(*mut c_void) -> i32;
                        let lock: FnLock = std::mem::transmute(buf.vtable_fn(3));
                        let unlock: FnUnlock = std::mem::transmute(buf.vtable_fn(4));
                        let mut data_ptr: *mut u8 = ptr::null_mut();
                        let mut max_len = 0u32;
                        let mut cur_len = 0u32;
                        if lock(buf.0, &mut data_ptr, &mut max_len, &mut cur_len) >= 0
                            && !data_ptr.is_null()
                            && cur_len > 0
                        {
                            let raw = std::slice::from_raw_parts(data_ptr, cur_len as usize);
                            if is_float && bits == 32 {
                                let step = 4 * ch;
                                for frame in raw.chunks_exact(step) {
                                    let mut sum = 0.0f32;
                                    for c in 0..ch {
                                        sum += f32::from_le_bytes([
                                            frame[c * 4],
                                            frame[c * 4 + 1],
                                            frame[c * 4 + 2],
                                            frame[c * 4 + 3],
                                        ]);
                                    }
                                    mono.push(sum / ch as f32);
                                }
                            } else if bits == 16 {
                                let step = 2 * ch;
                                for frame in raw.chunks_exact(step) {
                                    let mut sum = 0.0f32;
                                    for c in 0..ch {
                                        let v = i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]);
                                        sum += v as f32 / 32768.0;
                                    }
                                    mono.push(sum / ch as f32);
                                }
                            } else if bits == 32 {
                                let step = 4 * ch;
                                for frame in raw.chunks_exact(step) {
                                    let mut sum = 0.0f32;
                                    for c in 0..ch {
                                        let v = i32::from_le_bytes([
                                            frame[c * 4],
                                            frame[c * 4 + 1],
                                            frame[c * 4 + 2],
                                            frame[c * 4 + 3],
                                        ]);
                                        sum += v as f32 / 2_147_483_648.0;
                                    }
                                    mono.push(sum / ch as f32);
                                }
                            }
                            let _ = unlock(buf.0);
                        }
                    }
                }
                if (flags & MF_SOURCE_READERF_ENDOFSTREAM) != 0 {
                    break;
                }
            }

            if mono.is_empty() {
                return Err("لم يُستخرج أي صوت من الملف.".into());
            }
            if rate == crate::audio::SAMPLE_RATE {
                Ok(mono)
            } else {
                Ok(crate::audio::resample_linear(&mono, rate, crate::audio::SAMPLE_RATE))
            }
        }
    }
}

#[cfg(windows)]
pub use imp::decode_with_mf;
