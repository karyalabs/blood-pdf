package bloodpdf

import (
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"sync"
)

var fontFiles = sync.OnceValue(func() map[string]string {
	home, _ := os.UserHomeDir()
	files := map[string]string{}
	for _, root := range []string{
		"/System/Library/Fonts", "/Library/Fonts", "/usr/share/fonts", "/usr/local/share/fonts", "/run/current-system/sw/share/X11/fonts", "/system/fonts",
		filepath.Join(os.Getenv("WINDIR"), "Fonts"), filepath.Join(home, "Library/Fonts"), filepath.Join(home, ".local/share/fonts"), filepath.Join(home, ".fonts"),
	} {
		filepath.WalkDir(root, func(path string, entry fs.DirEntry, err error) error {
			if err == nil && !entry.IsDir() {
				if name := strings.ToLower(entry.Name()); files[name] == "" {
					files[name] = path
				}
			}
			return nil
		})
	}
	return files
})

var fontCache sync.Map

// SystemFont answers the first of the font files names that this system has, or nil.
func SystemFont(names []string) []byte {
	key := strings.Join(names, "|")
	if font, ok := fontCache.Load(key); ok {
		return font.([]byte)
	}
	var font []byte
	for _, name := range names {
		if path := fontFiles()[strings.ToLower(name)]; path != "" {
			if data, err := os.ReadFile(path); err == nil {
				font = data
				break
			}
		}
	}
	fontCache.Store(key, font)
	return font
}
