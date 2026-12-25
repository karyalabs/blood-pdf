package bloodpdf

import (
	"encoding/binary"
	"math"
)

type Rect struct{ X0, Y0, X1, Y1 float32 }

type TargetKind int

const (
	Nothing TargetKind = iota
	ToPage
	ToURI
	ToFile
)

type Fit int

const (
	FitKeep Fit = iota
	FitZoom
	FitPage
	FitWidth
	FitHeight
	FitArea
)

// Target is where a link or an outline entry leads.
type Target struct {
	Kind TargetKind
	// Page is -1 when a link to a file names none.
	Page int
	// X and Y are NaN when left open.
	X, Y float32
	Fit  Fit
	Zoom float32
	Area Rect
	// URI may have any scheme, so check it before opening it.
	URI  string
	File string
}

type Link struct {
	// Areas has more than one when the link's text breaks across lines.
	Areas  []Rect
	Target Target
}

type OutlineItem struct {
	Title string
	// Depth is 0 for the top level. An item's children follow it, one deeper.
	Depth              int
	Open, Bold, Italic bool
	Color              uint32
	Target             Target
}

type Info struct{ Title, Author, Subject, Keywords, Creator, Producer, Created, Modified string }

type FieldKind int

const (
	TextField FieldKind = iota
	CheckBox
	RadioButton
	PushButton
	ListBox
	ComboBox
	Signature
)

type Field struct {
	// ID is 0 for a field that cannot be changed.
	ID                                                             uint32
	Kind                                                           FieldKind
	Name, Label, Value                                             string
	Area                                                           Rect
	Options                                                        []string
	Picked                                                         []uint32
	On, ReadOnly, Required, Multiline, Password, Several, Editable bool
	// Limit is the most characters a text field takes, or 0.
	Limit int
}

// reader reads the records that render/records.blood writes. The library and this file come from the same source, so a record that
// is too short is a bug, and panics.
type RequestKind byte

const (
	Alert RequestKind = iota
	Beep
	GoToPage
	Print
	OpenAddress
	Submit
	Focus
)

// Request is what a form asks for. Ask the reader before opening, printing or sending anything: scripts in the file decide what comes here.
type Request struct {
	Kind RequestKind
	// Text is the message, the address or the field.
	Text string
	Page int
	// Format, Fields and Empty say what a Submit sends; see Submission.
	Format string
	Fields []string
	Empty  bool
}

type reader struct{ rest []byte }

func (r *reader) take(n int) []byte {
	out := r.rest[:n]
	r.rest = r.rest[n:]
	return out
}

func (r *reader) u8() byte       { return r.take(1)[0] }
func (r *reader) u32() uint32    { return binary.LittleEndian.Uint32(r.take(4)) }
func (r *reader) f32() float32   { return math.Float32frombits(r.u32()) }
func (r *reader) string() string { return string(r.take(int(r.u32()))) }
func (r *reader) rect() Rect     { return Rect{r.f32(), r.f32(), r.f32(), r.f32()} }

func list[T any](r *reader, item func(*reader) T) []T {
	out := make([]T, r.u32())
	for i := range out {
		out[i] = item(r)
	}
	return out
}

func (r *reader) target() Target {
	t := Target{Kind: TargetKind(r.u8())}
	switch t.Kind {
	case ToPage:
		t.Page, t.X, t.Y, t.Fit = int(r.u32()), r.f32(), r.f32(), Fit(r.u8())
		a, b := r.f32(), r.f32()
		if t.Fit == FitZoom {
			t.Zoom = a
		} else if t.Fit == FitArea {
			t.Area = Rect{t.X, t.Y, a, b}
		}
	case ToURI:
		t.URI = r.string()
	case ToFile:
		t.File, t.Page = r.string(), int(int32(r.u32()))
	}
	return t
}

func (r *reader) link() Link { return Link{list(r, (*reader).rect), r.target()} }

func (r *reader) outlineItem() OutlineItem {
	depth, flags, color := int(r.u32()), r.u8(), r.u32()
	return OutlineItem{r.string(), depth, flags&1 != 0, flags&2 != 0, flags&4 != 0, color, r.target()}
}

func (r *reader) request() Request {
	kind, number := RequestKind(r.u8()), int(r.u32())
	q := Request{Kind: kind, Text: r.string(), Format: r.string(), Fields: list(r, (*reader).string), Empty: kind == Submit && number == 1}
	if kind == GoToPage {
		q.Page = number
	}
	return q
}

func (r *reader) field() Field {
	f := Field{ID: r.u32(), Kind: FieldKind(r.u8())}
	flags := r.u8()
	f.On, f.ReadOnly, f.Required, f.Multiline = flags&1 != 0, flags&2 != 0, flags&4 != 0, flags&8 != 0
	f.Password, f.Several, f.Editable = flags&16 != 0, flags&32 != 0, flags&64 != 0
	f.Area, f.Limit = r.rect(), int(r.u32())
	f.Name, f.Label, f.Value = r.string(), r.string(), r.string()
	f.Options, f.Picked = list(r, (*reader).string), list(r, (*reader).u32)
	return f
}
