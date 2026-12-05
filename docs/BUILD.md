# Tự build EasyKey

**Tiếng Việt** · [English](BUILD.en.md)

Bạn có thể tự build EasyKey thay vì tải bản phát hành. Cách chương trình chạy nằm ở [tài liệu thiết kế](DESIGN.md).

**Build trên máy**

1. Cài Visual Studio có workload **Desktop development with C++** và toolset **v145**. `EasyKey.vcxproj` đặt `PlatformToolset` là `v145` và `LanguageStandard` là `stdcpp23`. Visual Studio 2022 chỉ có toolset v143, nên bản đó không build được cây mã này. Runner GitLab ghi trong `.gitlab-ci.yml` dùng Visual Studio 2026 Build Tools (MSVC 14.52).
2. Lấy mã: `git clone https://github.com/iamcino/EasyKey.git`, hoặc Code › Download ZIP trên GitHub.
3. Mở `Sources/EasyKey/win32/EasyKey/EasyKey.sln`. Chọn cấu hình `Release` và nền `x64`, rồi Build › Build Solution.
4. File chạy nằm ở `Sources/EasyKey/win32/EasyKey/x64/Release/EasyKey.exe`.

Hoặc, trong Developer PowerShell của bản Visual Studio đó:

```
msbuild Sources\EasyKey\win32\EasyKey\EasyKey.sln -p:Configuration=Release -p:Platform=x64
```

**Build trên GitHub, không cần cài Visual Studio**

Fork repo. Mỗi lần push hoặc mở pull request vào nhánh `master`, workflow MSBuild chạy test engine (Windows, Linux, và một lượt ASan/UBSan trên Linux) rồi build `EasyKey.exe`. Vào tab Actions, mở lần chạy, tải artifact tên `EasyKey`.

Trang phát hành được tạo khi push tag trùng `versionName` trong `version.json` (hiện là `1.2.0`), hoặc khi chạy tay workflow trên `master`: Actions › MSBuild › Run workflow. Bản phát hành được ký. Artifact của một lần build thường thì không ký.

**Chạy test engine**

Cần [CMake](https://cmake.org) và một trình biên dịch C++. Lệnh này chạy được trên Windows và Linux:

```
cmake -S Sources/EasyKey/tests -B build
cmake --build build --config Release
ctest --test-dir build -C Release
```

File tự build không có chữ ký của bản phát hành, nên có thể gặp cảnh báo như mục [Cảnh báo của Windows](../README.md#cảnh-báo-của-windows).
