/* Throwaway. usage: dlopen_check LIB... - loads each library with the real Android linker and says which ones it refuses. */
#include <dlfcn.h>
#include <stdio.h>

int main(int argc, char **argv) {
    int bad = 0;
    for (int i = 1; i < argc; i++) {
        void *h = dlopen(argv[i], RTLD_NOW);
        if (h) printf("LOADED %s\n", argv[i]);
        else { printf("REFUSED %s: %s\n", argv[i], dlerror()); bad++; }
    }
    return bad;
}
