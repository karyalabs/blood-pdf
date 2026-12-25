// go run ./example FILE.pdf [OUT.png]: prints what the file says about itself and draws page 1, and fills in its first text field.
package main

import (
	"fmt"
	"image/png"
	"log"
	"os"
	"slices"

	bloodpdf "github.com/karyalabs/blood-pdf/bindings/go"
)

func must[T any](value T, err error) T {
	if err != nil {
		log.Fatal(err)
	}
	return value
}

func main() {
	doc := must(bloodpdf.OpenFile(os.Args[1], nil))
	defer doc.Close()
	info, text, page := must(doc.Info()), must(doc.Text(0)), must(doc.Render(0, 2))
	fmt.Printf("%d pages, title '%s', %d characters on page 1, %dx%d pixels\n", doc.PageCount(), info.Title, len(text.Chars), page.Rect.Dx(), page.Rect.Dy())
	fields := must(doc.Fields(0))
	fmt.Printf("%d links and %d fields on page 1, %d outline entries, %d page labels\n", len(must(doc.Links(0))), len(fields), len(must(doc.Outline())), len(must(doc.PageLabels())))
	isText := func(f bloodpdf.Field) bool { return f.Kind == bloodpdf.TextField && f.ID != 0 }
	if at := slices.IndexFunc(fields, isText); at >= 0 {
		name := fields[at].Name
		if err := doc.SetText(fields[at], "Hi"); err != nil {
			log.Fatal(err)
		}
		saved := must(must(bloodpdf.Open(must(doc.Save()), nil)).Fields(0))
		at = slices.IndexFunc(saved, func(f bloodpdf.Field) bool { return f.Name == name })
		fmt.Printf("saved with '%s' in %s\n", saved[at].Value, name)
	}
	markdown, layers := must(doc.Export(0, 1, bloodpdf.Markdown)), must(doc.Layers())
	if err := doc.TurnView(1); err != nil {
		log.Fatal(err)
	}
	turned := must(doc.PagePixels(0, 1))
	fmt.Printf("%d bytes of Markdown on page 1, %d layers, turned (%d, %d)\n", len(markdown), len(layers), turned.Dx(), turned.Dy())
	if len(os.Args) > 2 {
		out := must(os.Create(os.Args[2]))
		defer out.Close()
		if err := png.Encode(out, page); err != nil {
			log.Fatal(err)
		}
	}
}
