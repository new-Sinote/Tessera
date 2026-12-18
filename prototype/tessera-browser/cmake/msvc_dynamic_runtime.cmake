# Force the CMake-built CEF wrapper library to use the dynamic MSVC runtime
# (/MD), matching rustc's default target and Servo's prebuilt mozjs library.
#
# The cef-dll-sys crate's build script asks CMake for `MultiThreaded` (/MT)
# and CEF's own CMake default for CEF_RUNTIME_LIBRARY_FLAG is `/MT`. Linking
# those objects with mozjs (/MD) fails with LNK2038/LNK2005, so this toolchain
# file overrides both cache entries during project configuration.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreadedDLL" CACHE STRING "" FORCE)
set(CEF_RUNTIME_LIBRARY_FLAG "/MD" CACHE STRING "" FORCE)

# Defining CMAKE_TOOLCHAIN_FILE makes the `cmake` crate skip passing
# -DCMAKE_C_COMPILER/-DCMAKE_CXX_COMPILER, so locate cl.exe here when the
# caller did not already configure a compiler (normal MSVC Build Tools layout).
if(NOT CMAKE_C_COMPILER AND NOT CMAKE_CXX_COMPILER)
    file(GLOB _tessera_cl
        "$ENV{ProgramFiles}/Microsoft Visual Studio/*/*/VC/Tools/MSVC/*/bin/Hostx64/x64/cl.exe"
        "$ENV{ProgramW6432}/Microsoft Visual Studio/*/*/VC/Tools/MSVC/*/bin/Hostx64/x64/cl.exe"
        "C:/Program Files (x86)/Microsoft Visual Studio/*/*/VC/Tools/MSVC/*/bin/Hostx64/x64/cl.exe"
        "C:/Program Files/Microsoft Visual Studio/*/*/VC/Tools/MSVC/*/bin/Hostx64/x64/cl.exe")
    if(_tessera_cl)
        list(SORT _tessera_cl)
        list(GET _tessera_cl -1 _tessera_cl_exe)
        set(CMAKE_C_COMPILER "${_tessera_cl_exe}" CACHE FILEPATH "" FORCE)
        set(CMAKE_CXX_COMPILER "${_tessera_cl_exe}" CACHE FILEPATH "" FORCE)
    endif()
endif()
