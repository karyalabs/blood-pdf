// Package bloodpdf reads and draws PDFs with the Blood PDF engine.
//
// Pages count from 0. Positions are in points from the top left corner of the page as shown.
// Building needs cgo and the engine's library in ../lib/<os>-<arch>, which bindings/build.sh puts there, or CGO_LDFLAGS=-L<folder>.
package bloodpdf

// #cgo linux,amd64 LDFLAGS: -L${SRCDIR}/../lib/linux-x64
// #cgo linux,arm64 LDFLAGS: -L${SRCDIR}/../lib/linux-arm64
// #cgo darwin,arm64 LDFLAGS: -L${SRCDIR}/../lib/macos-arm64
// #cgo darwin,amd64 LDFLAGS: -L${SRCDIR}/../lib/macos-x64
// #cgo windows,amd64 LDFLAGS: -L${SRCDIR}/../lib/windows-x64
// #cgo LDFLAGS: -lpdfrender
// #cgo !windows LDFLAGS: -lm
import "C"

import (
	"fmt"
	"image"
	"math"
	"os"
	"runtime"
	"strings"
	"sync"
	"time"
)

const fontWanted = -8

// Error is the engine's number for why a call failed.
type Error int64

const (
	Unreadable     Error = -1
	NoSuchPage     Error = -2
	Unsupported    Error = -4 // a PDF feature the engine does not have, or a value the field does not take
	TooLarge       Error = -5
	Closed         Error = -7
	PasswordNeeded Error = -9
	Internal       Error = trapped
)

func (e Error) Error() string {
	switch e {
	case Unreadable:
		return "not a readable PDF"
	case NoSuchPage:
		return "no such page"
	case Unsupported:
		return "unsupported PDF feature, or a value the field does not take"
	case TooLarge:
		return "past a safety limit"
	case Closed:
		return "the document is closed"
	case PasswordNeeded:
		return "needs a password, or another one"
	case Internal:
		return "internal engine error"
	}
	return fmt.Sprintf("error %d", int64(e))
}

// Document is an open file. Any goroutine may use it, one call at a time; open the file again to draw on several at once.
type Document struct {
	lock   sync.Mutex
	handle uint64
	data   []byte
	pages  int
	fonts  func(names []string) []byte
}

// Options may be nil. Fonts finds fonts that a file does not carry: it gets the names of font files, best first, and answers the
// bytes of one or nil. Without it they come from the system's font folders.
type Options struct {
	Password string
	Fonts    func(names []string) []byte
}

func OpenFile(path string, options *Options) (*Document, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	return Open(data, options)
}

// Open reads a file from memory. Do not change data until the document is closed.
func Open(data []byte, options *Options) (*Document, error) {
	if options == nil {
		options = &Options{}
	}
	d := &Document{data: data, fonts: options.Fonts}
	if d.fonts == nil {
		d.fonts = SystemFont
	}
	pages := nativeOpen(data, []byte(options.Password), &d.handle)
	if pages < 0 {
		return nil, Error(pages)
	}
	d.pages = int(pages)
	runtime.SetFinalizer(d, (*Document).Close)
	return d, nil
}

func (d *Document) Close() {
	d.lock.Lock()
	defer d.lock.Unlock()
	if d.handle != 0 {
		nativeClose(d.handle)
		d.handle, d.data = 0, nil
	}
}

func (d *Document) PageCount() int { return d.pages }

func (d *Document) supplyFont() int64 {
	slot := nativeFontWanted(d.handle, d.data)
	if slot < 0 {
		return slot
	}
	names := make([]byte, 1024)
	size := nativeFontFiles(uint64(slot), names)
	if size < 0 {
		return size
	}
	return nativeAddFont(d.handle, d.data, uint64(slot), d.fonts(strings.Split(string(names[:size]), "|")))
}

// call runs f again for each font the page turns out to need. The caller holds the lock.
func (d *Document) call(f func() int64) (int64, error) {
	if d.handle == 0 {
		return 0, Closed
	}
	code := f()
	for code == fontWanted {
		if code = d.supplyFont(); code == 0 {
			code = f()
		}
	}
	if code < 0 {
		return 0, Error(code)
	}
	return code, nil
}

// kept answers the record that f makes and keeps.
func (d *Document) kept(f func() int64) ([]byte, error) {
	d.lock.Lock()
	defer d.lock.Unlock()
	size, err := d.call(f)
	if err != nil {
		return nil, err
	}
	out := make([]byte, size)
	_, err = d.call(func() int64 { return nativeCopy(d.handle, d.data, out) })
	return out, err
}

// PageSize is in points.
func (d *Document) PageSize(page int) (width, height float64, err error) {
	d.lock.Lock()
	defer d.lock.Unlock()
	size := make([]float64, 2)
	_, err = d.call(func() int64 { return nativePageSize(d.handle, d.data, uint64(page), size) })
	return size[0], size[1], err
}

// PagePixels is the size Render draws a page at.
func (d *Document) PagePixels(page int, scale float64) (image.Rectangle, error) {
	width, height, err := d.PageSize(page)
	pixels := func(points float64) int { return int(math.Max(1, math.Floor(points*scale+0.999999))) }
	return image.Rect(0, 0, pixels(width), pixels(height)), err
}

// Render draws a page on white at scale pixels per point.
func (d *Document) Render(page int, scale float64) (*image.RGBA, error) {
	area, err := d.PagePixels(page, scale)
	if err != nil {
		return nil, err
	}
	return d.RenderTile(page, scale, area)
}

// RenderTile draws only the pixels tile of a page.
func (d *Document) RenderTile(page int, scale float64, tile image.Rectangle) (*image.RGBA, error) {
	if tile.Min.X < 0 || tile.Min.Y < 0 || tile.Empty() || tile.Max.X > math.MaxInt32 || tile.Max.Y > math.MaxInt32 || tile.Dx() > math.MaxInt32/tile.Dy() {
		return nil, TooLarge
	}
	out := image.NewRGBA(tile)
	d.lock.Lock()
	defer d.lock.Unlock()
	_, err := d.call(func() int64 {
		return nativeRender(d.handle, d.data, uint64(page), scale, uint32(tile.Min.X), uint32(tile.Min.Y), uint32(tile.Dx()), uint32(tile.Dy()), out.Pix)
	})
	return out, err
}

// Char is what one character of a page reads as, and where it is.
type Char struct {
	// Start is the byte of PageText.Text it starts at.
	Start int
	// Box is empty for spaces and line ends that the page only leaves room for.
	Box Rect
}

type PageText struct {
	Text  string
	Chars []Char
}

func (d *Document) Text(page int) (*PageText, error) {
	d.lock.Lock()
	defer d.lock.Unlock()
	size := make([]uint64, 2)
	if _, err := d.call(func() int64 { return nativeText(d.handle, d.data, uint64(page), size) }); err != nil {
		return nil, err
	}
	text, starts, boxes := make([]byte, size[0]), make([]uint32, size[1]), make([]float32, size[1]*4)
	if _, err := d.call(func() int64 { return nativeTextCopy(d.handle, d.data, text, starts, boxes) }); err != nil {
		return nil, err
	}
	out := &PageText{Text: string(text), Chars: make([]Char, size[1])}
	for i := range out.Chars {
		out.Chars[i] = Char{int(starts[i]), Rect{boxes[i*4], boxes[i*4+1], boxes[i*4+2], boxes[i*4+3]}}
	}
	return out, nil
}

type Format uint32

const (
	PlainText Format = iota
	Markdown
	HTML
)

// Export answers pages first up to last, which is left out, as text.
func (d *Document) Export(first, last int, format Format) (string, error) {
	record, err := d.kept(func() int64 { return nativeExport(d.handle, d.data, uint64(first), uint64(last), uint32(format)) })
	return string(record), err
}

type Layer struct {
	Shown bool
	Name  string
}

func (d *Document) Layers() ([]Layer, error) {
	record, err := d.kept(func() int64 { return nativeLayers(d.handle, d.data) })
	if err != nil {
		return nil, err
	}
	return list(&reader{record}, func(r *reader) Layer { return Layer{r.u8() == 1, r.string()} }), nil
}

// ShowLayer shows or hides the layer at that place in Layers, from now on.
func (d *Document) ShowLayer(index int, shown bool) error {
	return d.put(func() int64 { return nativeShowLayer(d.handle, d.data, uint64(index), number(shown)) })
}

// TurnView turns every page clockwise by quarter turns, on top of those before. Sizes, text, links and fields turn along.
func (d *Document) TurnView(quarters int) error {
	return d.put(func() int64 { return nativeTurnView(d.handle, d.data, int32(quarters)) })
}

// Recolor puts a page that Render drew on paper of another color, with ink for black, both 0xRRGGBB.
func Recolor(page *image.RGBA, paper, ink uint32) error {
	if code := nativeRecolor(page.Pix, paper, ink); code < 0 {
		return Error(code)
	}
	return nil
}

func (d *Document) Links(page int) ([]Link, error) {
	record, err := d.kept(func() int64 { return nativeLinks(d.handle, d.data, uint64(page)) })
	if err != nil {
		return nil, err
	}
	return list(&reader{record}, (*reader).link), nil
}

func (d *Document) Outline() ([]OutlineItem, error) {
	record, err := d.kept(func() int64 { return nativeOutline(d.handle, d.data) })
	if err != nil {
		return nil, err
	}
	return list(&reader{record}, (*reader).outlineItem), nil
}

// PageLabels is the label of every page; empty when the document does not number its pages itself.
func (d *Document) PageLabels() ([]string, error) {
	record, err := d.kept(func() int64 { return nativePageLabels(d.handle, d.data) })
	if err != nil {
		return nil, err
	}
	return list(&reader{record}, (*reader).string), nil
}

func (d *Document) Info() (*Info, error) {
	record, err := d.kept(func() int64 { return nativeInfo(d.handle, d.data) })
	if err != nil {
		return nil, err
	}
	r := &reader{record}
	return &Info{r.string(), r.string(), r.string(), r.string(), r.string(), r.string(), r.string(), r.string()}, nil
}

func (d *Document) Fields(page int) ([]Field, error) {
	record, err := d.kept(func() int64 { return nativeFields(d.handle, d.data, uint64(page)) })
	if err != nil {
		return nil, err
	}
	return list(&reader{record}, (*reader).field), nil
}

func (d *Document) put(f func() int64) error {
	d.lock.Lock()
	defer d.lock.Unlock()
	_, err := d.call(f)
	return err
}

func (d *Document) SetText(field Field, text string) error {
	return d.put(func() int64 { return nativeSetText(d.handle, d.data, uint64(field.ID), []byte(text)) })
}

// SetOn checks a box or picks a radio button, or takes that back.
func (d *Document) SetOn(field Field, on bool) error {
	return d.put(func() int64 { return nativeSetOn(d.handle, d.data, uint64(field.ID), number(on)) })
}

func number(on bool) uint32 {
	if on {
		return 1
	}
	return 0
}

// SetPicked picks rows of a list, counted from 0.
func (d *Document) SetPicked(field Field, rows []uint32) error {
	return d.put(func() int64 { return nativeSetPicked(d.handle, d.data, uint64(field.ID), rows) })
}

// Start runs the scripts that the form has for the moment it is opened.
func (d *Document) Start(now time.Time) error {
	_, offset := now.Zone()
	return d.put(func() int64 { return nativeStart(d.handle, d.data, float64(now.UnixMilli()+int64(offset)*1000)) })
}

// Press does what a click on a push button asks for. See TakeRequests too.
func (d *Document) Press(field Field) error {
	return d.put(func() int64 { return nativePress(d.handle, d.data, uint64(field.ID)) })
}

// Reset puts every field back to what the form starts with.
func (d *Document) Reset() error {
	return d.put(func() int64 { return nativeReset(d.handle, d.data) })
}

// TakeRequests answers what the form asked for since the last call, such as a message on why SetText was refused.
func (d *Document) TakeRequests() ([]Request, error) {
	record, err := d.kept(func() int64 { return nativeRequests(d.handle, d.data) })
	if err != nil {
		return nil, err
	}
	return list(&reader{record}, (*reader).request), nil
}

// Submission makes the data that a Submit request wants sent to its address. Nothing is sent.
func (d *Document) Submission(request Request) ([]byte, error) {
	format, ok := map[string]uint32{"HTML": 0, "FDF": 1, "XFDF": 2, "PDF": 3}[request.Format]
	if !ok {
		format = 1
	}
	var names []byte
	for _, name := range request.Fields {
		names = append(append(names, name...), 0)
	}
	return d.kept(func() int64 { return nativeSubmission(d.handle, d.data, format, names, number(request.Empty)) })
}

// Save answers the bytes of the file with what was filled in.
func (d *Document) Save() ([]byte, error) {
	return d.kept(func() int64 { return nativeSave(d.handle, d.data) })
}
