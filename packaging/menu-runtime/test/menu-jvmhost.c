/* menu-jvmhost: a test program of the menu runtime's proof, never shipped. It starts Java 8 inside its own process
 * as the driver's libbluray 1.5.0 does on Windows and runs one class's main, so that the Java table can show what
 * Java may and may not do inside the launcher's containment (and, as its control, outside it) without a disc.
 *
 * Usage: menu-jvmhost.exe CLASS [ARG...]
 *
 * In this order:
 *  1. The driver's three preparations, jvmprep() (packaging/menu-runtime/jvmprep.c, linked in), in every run,
 *     contained or not, so both behave the same. Each prints its own line, once:
 *       JHOST prober ok|error E
 *       JHOST winsock ok|standin E|error E
 *       JHOST iftable ok|standin E|error E
 *     When one fails, the host ends with status 3 and loads no Java (fail closed).
 *  2. jvm.dll from JAVA_HOME (the environment variable; the registry is not read), in the folders libbluray's
 *     JAVA_HOME lookup tries, in its order: jre\bin\server, bin\server, jre\bin\client, bin\client (a JDK 8 holds
 *     the first, a JRE 8 the second). Each file found is loaded as libbluray loads it, with only this program's own
 *     folder and System32 searched for what it needs. When none loads that way, the first one found is loaded as
 *     libbluray's other loader does: System32 first, then with JAVA_HOME\bin added to the folders searched, and
 *     that folder taken away again after. The line says which way worked:
 *       JHOST load_jvm ok via=java_home|dll_dir dir=D
 *  3. The runtime made with libbluray's options for Java 8 (-Xms256M -Xmx256M -Xss2048k and an empty
 *     javax.accessibility.assistive_technologies), -Djava.awt.headless=true, and the class path LIBBLURAY_CP
 *     followed by menu-jprobe.jar. LIBBLURAY_CP is the environment variable the launcher sets for libbluray, a folder
 *     that ends with \ or /. java.io.tmpdir and user.home are not set here: the launcher passes them in
 *     JAVA_TOOL_OPTIONS, which Java reads itself. The options are given in the ANSI code page, as libbluray gives
 *     them, and an option Java does not know is an error.
 *  4. CLASS's main(String[]) with ARG... as its arguments, then the runtime's end.
 *
 * Its lines go to standard output, unbuffered, each ending with a line feed alone. A step of its own that fails
 * prints one line and ends with status 3:
 *       JHOST usage|java_home|class_path|load_jvm|symbol|options|create_vm|find_class|find_main|args error CODE
 * CODE is a Windows error code, or the runtime's own result for create_vm. An exception out of main prints
 * "JHOST call error 1" and ends with status 1; a failed end of the runtime prints "JHOST destroy error CODE" and,
 * if main returned, ends with status 3. Otherwise the status is 0. Nothing is written to standard error: an
 * exception is cleared, not described, so no message of Java's leaves the program.
 *
 * Built by packaging/menu-runtime/build.sh with the pinned cross-compiler, against the JNI header in libbluray's own
 * source archive, into test/ of the out folder. This file is part of lazymkv and is under lazymkv's MIT licence.
 */
#define __USE_MINGW_ANSI_STDIO 1
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>
#include <jni.h>

#include "jvmprep.h"

#define EXIT_HOST 3
#define EXIT_EXCEPTION 1
/* The longest path or option this program builds, in wide characters with its end. */
#define WIDE_MAX 4096
/* The number of the runtime's options, as step 3 above lists them. */
#define OPTION_COUNT 6

/* A Java string is made from the arguments' wide characters directly: both must be 16 bits wide. */
typedef char wchar_is_16_bits[sizeof(wchar_t) == sizeof(jchar) ? 1 : -1];

typedef jint(JNICALL *create_vm_fn)(JavaVM **vm, void **env, void *args);

/* libbluray's JAVA_HOME lookup, in its order: the folder's name as a path and as the line prints it. */
static const struct {
    const wchar_t *path;
    const char *shown;
} JVM_FOLDERS[] = {
    {L"jre\\bin\\server", "jre\\bin\\server"},
    {L"bin\\server", "bin\\server"},
    {L"jre\\bin\\client", "jre\\bin\\client"},
    {L"bin\\client", "bin\\client"},
};
#define JVM_FOLDER_COUNT (sizeof JVM_FOLDERS / sizeof JVM_FOLDERS[0])

/* One line for a failed step of the host's own, and the status it ends with. STEP is always a word of this file. */
static int step_failed(const char *step, unsigned long code)
{
    printf("JHOST %s error %lu\n", step, code);
    return EXIT_HOST;
}

/* DST = A followed by B and C, DST not one of them. 1 when it fits in CAP wide characters with its end, else 0 with
   DST empty. */
static int join3(wchar_t *dst, size_t cap, const wchar_t *a, const wchar_t *b, const wchar_t *c)
{
    size_t la = wcslen(a), lb = wcslen(b), lc = wcslen(c);
    if (cap == 0 || la >= cap || lb >= cap - la || lc >= cap - la - lb) {
        if (cap > 0)
            dst[0] = L'\0';
        return 0;
    }
    wmemcpy(dst, a, la);
    wmemcpy(dst + la, b, lb);
    wmemcpy(dst + la + lb, c, lc);
    dst[la + lb + lc] = L'\0';
    return 1;
}

/* An environment variable into BUF (CAP wide characters). 0 when it is set and fits, else a Windows error code. */
static DWORD read_variable(const wchar_t *name, wchar_t *buf, DWORD cap)
{
    DWORD n;
    SetLastError(ERROR_SUCCESS);
    n = GetEnvironmentVariableW(name, buf, cap);
    if (n == 0) {
        DWORD err = GetLastError();
        return err != ERROR_SUCCESS ? err : ERROR_ENVVAR_NOT_FOUND;
    }
    if (n >= cap)
        return ERROR_FILENAME_EXCED_RANGE;
    return 0;
}

/* libbluray's other loader: System32 only, then with FOLDER added to the folders searched and taken away after.
   NULL with *ERR set when it fails. */
static HMODULE load_with_folder(const wchar_t *dll, const wchar_t *folder, DWORD *err)
{
    DLL_DIRECTORY_COOKIE cookie;
    HMODULE h = LoadLibraryExW(dll, NULL, LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (h != NULL)
        return h;
    cookie = AddDllDirectory(folder);
    if (cookie == NULL) {
        *err = GetLastError();
        return NULL;
    }
    h = LoadLibraryExW(dll, NULL, LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS);
    *err = h == NULL ? GetLastError() : 0;
    if (!RemoveDllDirectory(cookie) && h != NULL) {
        /* The folder could not be taken away again: the process would search it for every later load. */
        *err = GetLastError();
        FreeLibrary(h);
        return NULL;
    }
    return h;
}

/* jvm.dll from JAVA_HOME, as step 2 of the header says. NULL after its line is printed. */
static HMODULE load_jvm(const wchar_t *java_home)
{
    wchar_t folder[WIDE_MAX], path[WIDE_MAX], first[WIDE_MAX], bin[WIDE_MAX];
    size_t i, found = JVM_FOLDER_COUNT;
    DWORD err = 0;
    HMODULE h;
    for (i = 0; i < JVM_FOLDER_COUNT; i++) {
        if (!join3(folder, WIDE_MAX, java_home, L"\\", JVM_FOLDERS[i].path)
            || !join3(path, WIDE_MAX, folder, L"\\jvm.dll", L"")) {
            step_failed("load_jvm", ERROR_FILENAME_EXCED_RANGE);
            return NULL;
        }
        if (GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES)
            continue;
        h = LoadLibraryExW(path, NULL, LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
        if (h != NULL) {
            printf("JHOST load_jvm ok via=java_home dir=%s\n", JVM_FOLDERS[i].shown);
            return h;
        }
        printf("JHOST load_jvm error %lu via=java_home dir=%s\n", GetLastError(), JVM_FOLDERS[i].shown);
        if (found == JVM_FOLDER_COUNT) {
            found = i;
            wcscpy(first, path);
        }
    }
    if (found == JVM_FOLDER_COUNT) {
        step_failed("load_jvm", ERROR_FILE_NOT_FOUND);
        return NULL;
    }
    if (!join3(bin, WIDE_MAX, java_home, L"\\bin", L"")) {
        step_failed("load_jvm", ERROR_FILENAME_EXCED_RANGE);
        return NULL;
    }
    h = load_with_folder(first, bin, &err);
    if (h == NULL) {
        printf("JHOST load_jvm error %lu via=dll_dir dir=%s\n", err, JVM_FOLDERS[found].shown);
        return NULL;
    }
    printf("JHOST load_jvm ok via=dll_dir dir=%s\n", JVM_FOLDERS[found].shown);
    return h;
}

/* WIDE in the ANSI code page, as libbluray converts the runtime's options, in a new buffer; NULL when a character
   has no exact form there or memory runs out. Under the UTF-8 code page Windows takes no flags and no default
   character, and every character has its form. */
static char *in_code_page(const wchar_t *wide)
{
    BOOL utf8 = GetACP() == CP_UTF8;
    DWORD flags = utf8 ? 0 : WC_NO_BEST_FIT_CHARS;
    BOOL lossy = FALSE;
    char *s;
    int n = WideCharToMultiByte(CP_ACP, flags, wide, -1, NULL, 0, NULL, utf8 ? NULL : &lossy);
    if (n <= 0 || lossy)
        return NULL;
    s = malloc((size_t)n);
    if (s == NULL)
        return NULL;
    if (WideCharToMultiByte(CP_ACP, flags, wide, -1, s, n, NULL, utf8 ? NULL : &lossy) != n || lossy) {
        free(s);
        return NULL;
    }
    return s;
}

/* The class's name for FindClass: printable ASCII without a space, a dot read as a slash. 0 when it is not such a
   name or does not fit in CAP bytes with its end. */
static int class_name(const wchar_t *given, char *name, size_t cap)
{
    size_t i;
    for (i = 0; given[i] != L'\0'; i++) {
        if (i + 1 >= cap || given[i] < 0x21 || given[i] > 0x7E)
            return 0;
        name[i] = given[i] == L'.' ? '/' : (char)given[i];
    }
    if (i == 0)
        return 0;
    name[i] = '\0';
    return 1;
}

static void free_options(JavaVMOption *options, int count)
{
    int k;
    for (k = 0; k < count; k++)
        free(options[k].optionString);
}

/* Steps 3 and 4 of the header with jvm.dll loaded as LIB; the status to end with. */
static int run_class(HMODULE lib, const wchar_t *class_path, int argc, wchar_t **argv)
{
    const wchar_t *wide[OPTION_COUNT];
    JavaVMOption options[OPTION_COUNT];
    JavaVMInitArgs init;
    JavaVM *vm = NULL;
    JNIEnv *env = NULL;
    FARPROC symbol;
    create_vm_fn create;
    jclass cls, string_cls;
    jmethodID main_id;
    jobjectArray args;
    char name[256];
    jint r;
    int k, status = 0;

    symbol = GetProcAddress(lib, "JNI_CreateJavaVM");
    if (symbol == NULL)
        return step_failed("symbol", GetLastError());
    create = (create_vm_fn)(void (*)(void))symbol;

    wide[0] = L"-Xms256M";
    wide[1] = L"-Xmx256M";
    wide[2] = L"-Xss2048k";
    wide[3] = L"-Djavax.accessibility.assistive_technologies= ";
    wide[4] = L"-Djava.awt.headless=true";
    wide[5] = class_path;
    memset(options, 0, sizeof options);
    for (k = 0; k < OPTION_COUNT; k++) {
        options[k].optionString = in_code_page(wide[k]);
        if (options[k].optionString == NULL) {
            free_options(options, k);
            return step_failed("options", ERROR_NO_UNICODE_TRANSLATION);
        }
    }
    memset(&init, 0, sizeof init);
    init.version = JNI_VERSION_1_4;
    init.nOptions = OPTION_COUNT;
    init.options = options;
    init.ignoreUnrecognized = JNI_FALSE;
    r = create(&vm, (void **)&env, &init);
    free_options(options, OPTION_COUNT);
    if (r != JNI_OK || vm == NULL || env == NULL) {
        /* The runtime's result is a JNI code, negative when it failed, so it is printed with its sign. */
        printf("JHOST create_vm error %ld\n", (long)r);
        return EXIT_HOST;
    }

    if (!class_name(argv[1], name, sizeof name))
        return step_failed("find_class", ERROR_INVALID_NAME);
    cls = (*env)->FindClass(env, name);
    if (cls == NULL) {
        (*env)->ExceptionClear(env);
        return step_failed("find_class", 1);
    }
    main_id = (*env)->GetStaticMethodID(env, cls, "main", "([Ljava/lang/String;)V");
    if (main_id == NULL) {
        (*env)->ExceptionClear(env);
        return step_failed("find_main", 1);
    }
    string_cls = (*env)->FindClass(env, "java/lang/String");
    args = string_cls == NULL ? NULL : (*env)->NewObjectArray(env, (jsize)(argc - 2), string_cls, NULL);
    if (args == NULL) {
        (*env)->ExceptionClear(env);
        return step_failed("args", 1);
    }
    for (k = 2; k < argc; k++) {
        size_t len = wcslen(argv[k]);
        jstring s;
        if (len > 0x7FFFFFFF)
            return step_failed("args", ERROR_FILENAME_EXCED_RANGE);
        s = (*env)->NewString(env, (const jchar *)argv[k], (jsize)len);
        if (s == NULL) {
            (*env)->ExceptionClear(env);
            return step_failed("args", 1);
        }
        (*env)->SetObjectArrayElement(env, args, k - 2, s);
        if ((*env)->ExceptionCheck(env)) {
            (*env)->ExceptionClear(env);
            return step_failed("args", 1);
        }
        (*env)->DeleteLocalRef(env, s);
    }

    (*env)->CallStaticVoidMethod(env, cls, main_id, args);
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
        printf("JHOST call error 1\n");
        status = EXIT_EXCEPTION;
    }
    r = (*vm)->DestroyJavaVM(vm);
    if (r != JNI_OK) {
        printf("JHOST destroy error %ld\n", (long)r);
        if (status == 0)
            status = EXIT_HOST;
    }
    return status;
}

int wmain(int argc, wchar_t **argv)
{
    wchar_t java_home[WIDE_MAX], cp_folder[WIDE_MAX], class_path[WIDE_MAX];
    size_t cp_len;
    DWORD err;
    HMODULE lib;

    /* Unbuffered, so the host's lines and the class's stay in the order they were written; binary, so a line ends
       with a line feed alone, as the driver's do. Java writes to the same handle with its own buffers. */
    if (_setmode(_fileno(stdout), _O_BINARY) == -1 || setvbuf(stdout, NULL, _IONBF, 0) != 0)
        return EXIT_HOST;
    if (jvmprep(stdout) != 0)
        return EXIT_HOST;
    if (argc < 2)
        return step_failed("usage", ERROR_INVALID_PARAMETER);

    err = read_variable(L"JAVA_HOME", java_home, WIDE_MAX);
    if (err != 0)
        return step_failed("java_home", err);
    err = read_variable(L"LIBBLURAY_CP", cp_folder, WIDE_MAX);
    if (err != 0)
        return step_failed("class_path", err);
    cp_len = wcslen(cp_folder);
    if (cp_len == 0 || (cp_folder[cp_len - 1] != L'\\' && cp_folder[cp_len - 1] != L'/'))
        return step_failed("class_path", ERROR_BAD_PATHNAME);
    if (!join3(class_path, WIDE_MAX, L"-Djava.class.path=", cp_folder, L"menu-jprobe.jar"))
        return step_failed("class_path", ERROR_FILENAME_EXCED_RANGE);

    lib = load_jvm(java_home);
    if (lib == NULL)
        return EXIT_HOST;
    return run_class(lib, class_path, argc, argv);
}
