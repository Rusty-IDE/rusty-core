// The program the tests look into. build.sh makes the files beside it.

int puts(const char *text);

static const char *const words[] = {"first word in a table", "second word in a table"};

__attribute__((noinline)) static int greet(int which) {
    puts(which > 1 ? "hello from the test program" : words[which]);
    return which + 1;
}

#ifdef _WIN32
typedef unsigned short wide;
__declspec(dllexport) const wide *wide_text(void) { return L"wide text of Windows"; }
__declspec(dllexport)
#endif
int run_greeting(int which) { return greet(which) + greet(which + 1); }

// Longer than what is shown, and without an end nearby, as the texts of Rust and Go are.
#define TEN(text) text text text text text text text text text text
const char *long_text(void) { return TEN(TEN("endless ")); }

#ifdef _WIN32
int putchar(int letter);
__declspec(dllexport) int end_line(void) { return putchar('\n') + 1; }
#endif

#ifdef __APPLE__
int main(int count, char **arguments) { return run_greeting(count); }
#endif
