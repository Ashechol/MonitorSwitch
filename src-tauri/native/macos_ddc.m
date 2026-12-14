#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <IOKit/IOKitLib.h>
#import <IOKit/graphics/IOGraphicsLib.h>
#include <dlfcn.h>
#include <stdint.h>
#include <string.h>
#include <unistd.h>

typedef CFTypeRef (*IOAVServiceCreateWithServiceFn)(CFAllocatorRef, io_service_t);
typedef IOReturn (*IOAVServiceWriteI2CFn)(CFTypeRef, uint32_t, uint32_t, void *, uint32_t);
typedef IOReturn (*IOAVServiceReadI2CFn)(CFTypeRef, uint32_t, uint32_t, void *, uint32_t);
typedef CFDictionaryRef (*CoreDisplayCreateInfoDictFn)(CGDirectDisplayID);

static IOAVServiceCreateWithServiceFn g_av_create = NULL;
static IOAVServiceWriteI2CFn g_av_write = NULL;
static IOAVServiceReadI2CFn g_av_read = NULL;
static CoreDisplayCreateInfoDictFn g_cd_info_dict = NULL;

static void ensure_symbols_loaded(void) {
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        g_av_create = (IOAVServiceCreateWithServiceFn)dlsym(RTLD_DEFAULT, "IOAVServiceCreateWithService");
        g_av_write = (IOAVServiceWriteI2CFn)dlsym(RTLD_DEFAULT, "IOAVServiceWriteI2C");
        g_av_read = (IOAVServiceReadI2CFn)dlsym(RTLD_DEFAULT, "IOAVServiceReadI2C");
        g_cd_info_dict = (CoreDisplayCreateInfoDictFn)dlsym(RTLD_DEFAULT, "CoreDisplay_DisplayCreateInfoDictionary");
    });
}

static NSString *display_name_for_id(CGDirectDisplayID display_id) {
    ensure_symbols_loaded();
    if (g_cd_info_dict != NULL) {
        CFDictionaryRef info = g_cd_info_dict(display_id);
        if (info != NULL) {
            NSDictionary *dict = (__bridge_transfer NSDictionary *)info;
            NSDictionary *names = dict[@"DisplayProductName"];
            if ([names isKindOfClass:[NSDictionary class]] && names.count > 0) {
                NSString *en = names[@"en_US"];
                if ([en isKindOfClass:[NSString class]] && en.length > 0) {
                    return en;
                }
                for (id val in names.allValues) {
                    if ([val isKindOfClass:[NSString class]] && [val length] > 0) {
                        return (NSString *)val;
                    }
                }
            }
        }
    }
    return [NSString stringWithFormat:@"Display %u", (unsigned int)display_id];
}

// Find an IOAVService matching an external display on Apple Silicon.
// Matches via DisplayAttributes/ProductAttributes ProductName or falls back by external index.
static CFTypeRef find_av_service_for_display(CGDirectDisplayID target_display_id) {
    ensure_symbols_loaded();
    if (g_av_create == NULL || g_av_write == NULL) {
        return NULL;
    }

    NSString *target_name = display_name_for_id(target_display_id);
    uint32_t target_vendor = CGDisplayVendorNumber(target_display_id);
    uint32_t target_model = CGDisplayModelNumber(target_display_id);

    // Compute index among external displays as a fallback ordering cue
    CGDirectDisplayID displays[16];
    uint32_t display_count = 0;
    int external_index = -1;
    if (CGGetOnlineDisplayList(16, displays, &display_count) == kCGErrorSuccess) {
        int ext_idx = 0;
        for (uint32_t i = 0; i < display_count; i++) {
            if (!CGDisplayIsBuiltin(displays[i])) {
                if (displays[i] == target_display_id) {
                    external_index = ext_idx;
                    break;
                }
                ext_idx++;
            }
        }
    }

    io_iterator_t iter = 0;
    CFMutableDictionaryRef matching = IOServiceMatching("DCPAVServiceProxy");
    if (matching == NULL) {
        return NULL;
    }
    if (IOServiceGetMatchingServices(kIOMainPortDefault, matching, &iter) != KERN_SUCCESS) {
        return NULL;
    }

    CFTypeRef fallback_service = NULL;
    CFTypeRef matched_service = NULL;
    int candidate_idx = 0;

    io_service_t service;
    while ((service = IOIteratorNext(iter)) != 0) {
        CFTypeRef locationRef = IORegistryEntryCreateCFProperty(service, CFSTR("Location"), kCFAllocatorDefault, 0);
        BOOL is_external = YES;
        if (locationRef != NULL) {
            if (CFGetTypeID(locationRef) == CFStringGetTypeID()) {
                NSString *loc = (__bridge NSString *)locationRef;
                if ([loc isEqualToString:@"Embedded"]) {
                    is_external = NO;
                }
            }
            CFRelease(locationRef);
        }

        if (!is_external) {
            IOObjectRelease(service);
            continue;
        }

        BOOL name_match = NO;
        BOOL id_match = NO;

        CFTypeRef attrsRef = IORegistryEntrySearchCFProperty(
            service,
            kIOServicePlane,
            CFSTR("DisplayAttributes"),
            kCFAllocatorDefault,
            kIORegistryIterateRecursively | kIORegistryIterateParents
        );
        if (attrsRef != NULL) {
            if (CFGetTypeID(attrsRef) == CFDictionaryGetTypeID()) {
                NSDictionary *attrs = (__bridge NSDictionary *)attrsRef;
                NSDictionary *prod = attrs[@"ProductAttributes"];
                if ([prod isKindOfClass:[NSDictionary class]]) {
                    NSString *pname = prod[@"ProductName"];
                    if ([pname isKindOfClass:[NSString class]] && pname.length > 0) {
                        if ([pname caseInsensitiveCompare:target_name] == NSOrderedSame ||
                            [target_name rangeOfString:pname options:NSCaseInsensitiveSearch].location != NSNotFound ||
                            [pname rangeOfString:target_name options:NSCaseInsensitiveSearch].location != NSNotFound) {
                            name_match = YES;
                        }
                    }
                    NSNumber *pid = prod[@"ProductID"];
                    if ([pid isKindOfClass:[NSNumber class]] && pid.unsignedIntValue == target_model) {
                        id_match = YES;
                    }
                    (void)target_vendor;
                }
            }
            CFRelease(attrsRef);
        }

        CFTypeRef av = g_av_create(kCFAllocatorDefault, service);
        IOObjectRelease(service);
        if (av == NULL) {
            continue;
        }

        if (name_match || id_match) {
            matched_service = av;
            break;
        }
        if (candidate_idx == external_index && fallback_service == NULL) {
            fallback_service = av;
        } else if (fallback_service == NULL) {
            fallback_service = av;
        } else {
            CFRelease(av);
        }
        candidate_idx++;
    }

    IOObjectRelease(iter);

    if (matched_service != NULL) {
        if (fallback_service != NULL) {
            CFRelease(fallback_service);
        }
        return matched_service;
    }
    return fallback_service;
}

int32_t msw_mac_get_vcp(uint32_t display_id, uint8_t vcp_code, uint32_t *out_current, uint32_t *out_max) {
    @autoreleasepool {
        ensure_symbols_loaded();
        if (g_av_write == NULL || g_av_read == NULL) {
            return -2;
        }
        if (CGDisplayIsBuiltin((CGDirectDisplayID)display_id)) {
            return -3;
        }
        CFTypeRef av = find_av_service_for_display((CGDirectDisplayID)display_id);
        if (av == NULL) {
            return -4;
        }

        uint8_t send[4];
        send[0] = 0x82;
        send[1] = 0x01;
        send[2] = vcp_code;
        send[3] = (uint8_t)(0x6E ^ 0x51 ^ send[0] ^ send[1] ^ send[2]);

        uint8_t recv[12];
        int32_t result = -1;

        for (int attempt = 0; attempt < 2; attempt++) {
            memset(recv, 0, sizeof(recv));
            IOReturn wr = g_av_write(av, 0x37, 0x51, send, sizeof(send));
            if (wr == kIOReturnSuccess) {
                usleep(45000);
                IOReturn rd = g_av_read(av, 0x37, 0x00, recv, sizeof(recv));
                if (rd == kIOReturnSuccess && recv[2] == 0x02 && recv[3] == 0x00 && recv[4] == vcp_code) {
                    uint32_t max_val = ((uint32_t)recv[6] << 8) | (uint32_t)recv[7];
                    uint32_t cur_val = ((uint32_t)recv[8] << 8) | (uint32_t)recv[9];
                    if (out_current != NULL) *out_current = cur_val;
                    if (out_max != NULL) *out_max = max_val;
                    result = 0;
                    break;
                }
            }
            usleep(40000);
        }

        CFRelease(av);
        return result;
    }
}

int32_t msw_mac_set_vcp(uint32_t display_id, uint8_t vcp_code, uint16_t value, int32_t retries) {
    @autoreleasepool {
        ensure_symbols_loaded();
        if (g_av_write == NULL) {
            return -2;
        }
        if (CGDisplayIsBuiltin((CGDirectDisplayID)display_id)) {
            return -3;
        }
        CFTypeRef av = find_av_service_for_display((CGDirectDisplayID)display_id);
        if (av == NULL) {
            return -4;
        }

        uint8_t data[6];
        data[0] = 0x84;
        data[1] = 0x03;
        data[2] = vcp_code;
        data[3] = (uint8_t)((value >> 8) & 0xFF);
        data[4] = (uint8_t)(value & 0xFF);
        data[5] = (uint8_t)(0x6E ^ 0x51 ^ data[0] ^ data[1] ^ data[2] ^ data[3] ^ data[4]);

        int32_t attempts = retries > 0 ? retries : 1;
        int32_t result = -1;

        for (int32_t i = 0; i < attempts; i++) {
            IOReturn wr = g_av_write(av, 0x37, 0x51, data, sizeof(data));
            if (wr == kIOReturnSuccess) {
                // Send a quick confirmation packet like m1ddc for monitors that drop the first write
                usleep(25000);
                (void)g_av_write(av, 0x37, 0x51, data, sizeof(data));
                result = 0;
                break;
            }
            usleep(60000);
        }

        CFRelease(av);
        return result;
    }
}

int32_t msw_mac_list_displays(char *out_json, int32_t out_cap, int32_t read_vcp) {
    @autoreleasepool {
        if (out_json == NULL || out_cap <= 2) {
            return -1;
        }

        CGDirectDisplayID displays[16];
        uint32_t count = 0;
        if (CGGetOnlineDisplayList(16, displays, &count) != kCGErrorSuccess) {
            snprintf(out_json, (size_t)out_cap, "[]");
            return 0;
        }

        NSMutableArray *list = [NSMutableArray arrayWithCapacity:count];
        for (uint32_t i = 0; i < count; i++) {
            CGDirectDisplayID did = displays[i];
            NSString *name = display_name_for_id(did);
            uint32_t vendor = CGDisplayVendorNumber(did);
            uint32_t model = CGDisplayModelNumber(did);
            BOOL active = CGDisplayIsActive(did) ? YES : NO;
            BOOL is_main = CGDisplayIsMain(did) ? YES : NO;
            BOOL builtin = CGDisplayIsBuiltin(did) ? YES : NO;
            size_t width = CGDisplayPixelsWide(did);
            size_t height = CGDisplayPixelsHigh(did);

            double refresh = 0.0;
            CGDisplayModeRef mode = CGDisplayCopyDisplayMode(did);
            if (mode != NULL) {
                size_t pw = CGDisplayModeGetPixelWidth(mode);
                size_t ph = CGDisplayModeGetPixelHeight(mode);
                if (pw > 0 && ph > 0) {
                    width = pw;
                    height = ph;
                }
                refresh = CGDisplayModeGetRefreshRate(mode);
                CGDisplayModeRelease(mode);
            }

            id vcp_obj = [NSNull null];
            if (read_vcp && active && !builtin) {
                uint32_t cur = 0, maxv = 0;
                if (msw_mac_get_vcp(did, 0x60, &cur, &maxv) == 0) {
                    vcp_obj = @(cur & 0xFF);
                }
            }

            NSDictionary *item = @{
                @"id": [NSString stringWithFormat:@"%u", (unsigned int)did],
                @"friendlyName": name ?: @"Display",
                @"modelCode": [NSString stringWithFormat:@"%04X-%04X", vendor, model],
                @"devicePath": [NSString stringWithFormat:@"cg://%u/%04X-%04X", (unsigned int)did, vendor, model],
                @"gdiName": [NSString stringWithFormat:@"%u", i + 1],
                @"active": @(active),
                @"available": @(YES),
                @"isPrimary": @(is_main),
                @"width": @((uint32_t)width),
                @"height": @((uint32_t)height),
                @"refreshRateHz": refresh > 0.0 ? @(refresh) : [NSNull null],
                @"currentVcp60": vcp_obj,
            };
            [list addObject:item];
        }

        NSError *err = nil;
        NSData *jsonData = [NSJSONSerialization dataWithJSONObject:list options:0 error:&err];
        if (err != nil || jsonData == nil) {
            snprintf(out_json, (size_t)out_cap, "[]");
            return -2;
        }

        NSUInteger len = jsonData.length;
        if ((int32_t)len >= out_cap) {
            return -3;
        }
        memcpy(out_json, jsonData.bytes, len);
        out_json[len] = '\0';
        return (int32_t)len;
    }
}
