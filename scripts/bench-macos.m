// Standalone probe. Compile outside the plugin as described in docs/performance.md.
#import <libproc.h>
#import <mach/mach_time.h>
#import <poll.h>
#import <sys/file.h>
#import "../native/bar_darwin.m"

// Exercise the same lifecycle as two MCP clients, with a private executable
// (the lock is per inode) and no access to the normal session directory.
static NSTask *client(NSString *exe) {
    NSTask *task = [[[NSTask alloc] init] autorelease];
    task.executableURL = [NSURL fileURLWithPath:exe];
    NSMutableDictionary *env = [NSProcessInfo.processInfo.environment mutableCopy];
    env[@"CODEX_HOME"] = env[@"HOME"] = exe.stringByDeletingLastPathComponent;
    task.environment = env;
    [env release];
    task.standardInput = [NSPipe pipe];
    task.standardOutput = [NSPipe pipe];
    NSError *err = nil;
    if (![task launchAndReturnError:&err]) {
        NSLog(@"%@", err);
        exit(1);
    }
    NSString *start = @"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"clientInfo\":{},\"capabilities\":{}}}\n"
                      @"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";
    [[task.standardInput fileHandleForWriting] writeData:[start dataUsingEncoding:NSUTF8StringEncoding]];
    NSFileHandle *output = [task.standardOutput fileHandleForReading];
    struct pollfd fd = {output.fileDescriptor, POLLIN, 0};
    if (poll(&fd, 1, 5000) <= 0) {
        fprintf(stderr, "MCP initialization timed out\n");
        exit(1);
    }
    NSData *reply = output.availableData;
    NSDictionary *json = [NSJSONSerialization JSONObjectWithData:reply options:0 error:nil];
    if (!json[@"result"][@"serverInfo"]) {
        fprintf(stderr, "Invalid MCP initialization response\n");
        exit(1);
    }
    return task;
}

static struct rusage_info_v0 sample(NSTask *task) {
    struct rusage_info_v0 usage;
    if (!task.running || proc_pid_rusage(task.processIdentifier, RUSAGE_INFO_V0, (rusage_info_t *)&usage)) {
        fprintf(stderr, "Cannot sample speedbar process\n");
        exit(1);
    }
    return usage;
}

static void checkFocus(void) {
    if ([NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier isEqual:bundle]) {
        fprintf(stderr, "Keep Codex in the background during this test\n");
        exit(1);
    }
}

static void idle(NSString *exe) {
    checkFocus();
    NSTask *owner = client(exe);
    [NSThread sleepForTimeInterval:1];
    int fd = open(exe.fileSystemRepresentation, O_RDONLY);
    if (fd < 0 || flock(fd, LOCK_EX | LOCK_NB) == 0 || errno != EWOULDBLOCK) {
        fprintf(stderr, "No overlay owner lock\n");
        exit(1);
    }
    close(fd);
    NSTask *standby = client(exe);
    [NSThread sleepForTimeInterval:2];
    mach_timebase_info_data_t clock;
    mach_timebase_info(&clock);
    for (int run = 0; run < 3; run++) @autoreleasepool {
        struct rusage_info_v0 a = sample(owner), b = sample(standby);
        double start = CACurrentMediaTime();
        for (int i = 0; i < 40; i++) {
            [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:.25]];
            checkFocus();
        }
        double elapsed = CACurrentMediaTime() - start;
        for (NSTask *task in @[owner, standby]) {
            struct rusage_info_v0 before = task == owner ? a : b, after = sample(task);
            double ticks = (after.ri_user_time - before.ri_user_time) + (after.ri_system_time - before.ri_system_time);
            double cpu = ticks * clock.numer / clock.denom / 1e9;
            printf("%s %.2f s  %.4f%% CPU  %.2f MiB RSS  %.2f MiB footprint\n",
                task == owner ? "hidden" : "standby", elapsed, 100 * cpu / elapsed,
                after.ri_resident_size / 1048576., after.ri_phys_footprint / 1048576.);
        }
    }
    for (NSTask *task in @[standby, owner]) {
        [[task.standardInput fileHandleForWriting] closeFile];
        [task waitUntilExit];
        if (task.terminationStatus) exit(1);
    }
}

// Reuse an offscreen bitmap, never order a window or encode a PNG.
static void native(void) {
    setupBar();
    NSView *view = bar.contentView;
    NSRect rect = iconRect();
    NSBitmapImageRep *bitmap = [view bitmapImageRepForCachingDisplayInRect:rect];
    if (!bitmap) {
        fprintf(stderr, "Cannot allocate icon bitmap\n");
        exit(1);
    }
    printf("Icon bitmap %ld x %ld\n", (long)bitmap.pixelsWide, (long)bitmap.pixelsHigh);
    for (int run = 0; run <= 5; run++) {
        double start = CACurrentMediaTime();
        for (int i = 0; i < 2000; i++) @autoreleasepool {
            IconStroke frame[] = {{2,1,5,.6},{7,2,8,1},{11,2,6+i%8,.8}};
            setIconBars(frame);
            [view cacheDisplayInRect:rect toBitmapImageRep:bitmap];
        }
        double draw = CACurrentMediaTime() - start;
        start = CACurrentMediaTime();
        for (int i = 0; i < 200; i++) @autoreleasepool {
            CFArrayRef windows = copyWindows();
            if (!windows) exit(1);
            CFRelease(windows);
        }
        if (run) printf("icon %.2f us  window list %.2f us\n", draw * 1e6 / 2000,
                        (CACurrentMediaTime() - start) * 1e6 / 200);
    }
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        NSString *dir = [NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
        NSFileManager *files = NSFileManager.defaultManager;
        NSError *err = nil;
        if (![files createDirectoryAtPath:dir withIntermediateDirectories:NO attributes:nil error:&err]) {
            NSLog(@"%@", err);
            return 1;
        }
        atexit_b(^{ @autoreleasepool { [files removeItemAtPath:dir error:nil]; } });
        NSString *copy = [dir stringByAppendingPathComponent:@"speedbar"];
        NSString *binary = argc == 2 ? @(argv[1]) : @"plugins/codex-speedbar/bin/speedbar";
        if (![files copyItemAtPath:binary toPath:copy error:&err]) {
            NSLog(@"%@", err);
            return 1;
        }
        idle(copy);
        native();
    }
}
