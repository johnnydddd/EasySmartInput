"""Optional, read-only Apple Silicon package energy counters for the benchmark."""

import ctypes as c
import re

POINTER = c.c_void_p
UTF8 = 0x08000100
JOULES = {"J": 1.0, "mJ": 1e-3, "uJ": 1e-6, "µJ": 1e-6, "nJ": 1e-9}


def bind(library, name, result, *arguments):
    function = getattr(library, name)
    function.restype = result
    function.argtypes = arguments
    return function


class EnergyMeter:
    def __init__(self):
        cf = c.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
        report = c.CDLL("/usr/lib/libIOReport.dylib")
        self.release = bind(cf, "CFRelease", None, POINTER)
        self.array_size = bind(cf, "CFArrayGetCount", c.c_long, POINTER)
        self.array_get = bind(cf, "CFArrayGetValueAtIndex", POINTER, POINTER, c.c_long)
        self.dict_get = bind(cf, "CFDictionaryGetValue", POINTER, POINTER, POINTER)
        self.string_get = bind(cf, "CFStringGetCString", c.c_bool, POINTER, POINTER, c.c_long, c.c_uint32)
        string = bind(cf, "CFStringCreateWithCString", POINTER, POINTER, c.c_char_p, c.c_uint32)
        copy_group = bind(report, "IOReportCopyChannelsInGroup", POINTER, POINTER, POINTER,
                          c.c_uint64, c.c_uint64, c.c_uint64)
        subscribe = bind(report, "IOReportCreateSubscription", POINTER, POINTER, POINTER,
                         c.POINTER(POINTER), c.c_uint64, POINTER)
        self.sample = bind(report, "IOReportCreateSamples", POINTER, POINTER, POINTER, POINTER)
        self.delta = bind(report, "IOReportCreateSamplesDelta", POINTER, POINTER, POINTER, POINTER)
        self.name = bind(report, "IOReportChannelGetChannelName", POINTER, POINTER)
        self.unit = bind(report, "IOReportChannelGetUnitLabel", POINTER, POINTER)
        self.integer = bind(report, "IOReportSimpleGetIntegerValue", c.c_int64, POINTER, c.c_int32)

        self.key = string(None, b"IOReportChannels", UTF8)
        group = string(None, b"Energy Model", UTF8)
        channels = copy_group(group, None, 0, 0, 0)
        self.release(group)
        if not channels:
            raise RuntimeError("IOReport Energy Model channels unavailable")
        self.channels = POINTER()
        self.subscription = subscribe(None, channels, c.byref(self.channels), 0, None)
        self.release(channels)
        if not self.subscription or not self.channels:
            raise RuntimeError("IOReport Energy Model subscription unavailable")

    def close(self):
        for value in (self.subscription, self.channels, self.key):
            self.release(value)

    def begin(self):
        sample = self.sample(self.subscription, self.channels, None)
        if not sample:
            raise RuntimeError("IOReport energy sample unavailable")
        return sample

    def read_and_release(self):
        sample = self.begin()
        try:
            return self.read(sample)
        finally:
            self.release(sample)

    def finish(self, first):
        try:
            last = self.begin()
            try:
                delta = self.delta(first, last, None)
                if not delta:
                    raise RuntimeError("IOReport energy delta unavailable")
                try:
                    return self.read(delta)
                finally:
                    self.release(delta)
            finally:
                self.release(last)
        finally:
            self.release(first)

    def read(self, delta):
        result = {}
        channels = self.dict_get(delta, self.key)
        if not channels:
            return result
        for index in range(self.array_size(channels)):
            channel = self.array_get(channels, index)
            name = self.text(self.name(channel))
            unit = self.text(self.unit(channel))
            value = self.integer(channel, 0)
            if unit not in JOULES or value < 0:
                continue
            if name.endswith("CPU Energy"):
                domain = "cpu"
            elif name.endswith("GPU Energy"):
                domain = "gpu"
            elif re.fullmatch(r"(?:DIE_?\d+_)?ANE\d*", name):
                domain = "ane"
            elif re.fullmatch(r"(?:DIE_?\d+_)?DRAM\d*", name):
                domain = "dram"
            else:
                continue
            result[domain] = result.get(domain, 0.0) + value * JOULES[unit]
        return result

    def text(self, pointer):
        buffer = c.create_string_buffer(128)
        if pointer and self.string_get(pointer, buffer, len(buffer), UTF8):
            return buffer.value.decode("utf-8")
        return ""
