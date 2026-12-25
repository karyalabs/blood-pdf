package bloodpdf

import (
	"fmt"
	"strings"
	"testing"
	"time"
)

func TestFormWorksThingsOutAndAsks(t *testing.T) {
	var file strings.Builder
	file.WriteString("%PDF-1.7\n")
	for i, body := range []string{
		"<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R 6 0 R]/CO[5 0 R]>>/OpenAction<</S/JavaScript/JS(app.alert('hello'))>>>>",
		"<</Type/Pages/Kids[3 0 R]/Count 1>>",
		"<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Annots[4 0 R 5 0 R 6 0 R]>>",
		"<</Subtype/Widget/Rect[10 70 90 85]/FT/Tx/T(a)/AA<</V<</S/JavaScript/JS(AFRange_Validate\\(false, 0, true, 9\\);)>>>>>>",
		"<</Subtype/Widget/Rect[10 40 90 55]/FT/Tx/T(total)/Ff 1/AA<</C<</S/JavaScript/JS(event.value = getField\\('a'\\).value * 3;)>>>>>>",
		"<</Subtype/Widget/Rect[10 10 90 25]/FT/Btn/Ff 65536/T(send)/A<</S/SubmitForm/F(https://example.org/)/Flags 4/Next<</S/ResetForm>>>>>>",
	} {
		fmt.Fprintf(&file, "%d 0 obj\n%s\nendobj\n", i+1, body)
	}
	file.WriteString("trailer<</Root 1 0 R>>\n")
	doc, err := Open([]byte(file.String()), nil)
	if err != nil {
		t.Fatal(err)
	}
	defer doc.Close()
	check := func(err error) {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
	}
	asked := func() []Request {
		t.Helper()
		all, err := doc.TakeRequests()
		check(err)
		return all
	}
	fields := func() []Field {
		t.Helper()
		all, err := doc.Fields(0)
		check(err)
		return all
	}
	check(doc.Start(time.Now()))
	if all := asked(); len(all) != 1 || all[0].Kind != Alert || all[0].Text != "hello" {
		t.Fatal(all)
	}
	if all := asked(); len(all) != 0 {
		t.Fatal(all)
	}
	check(doc.SetText(fields()[0], "4"))
	if total := fields()[1].Value; total != "12" {
		t.Fatal(total)
	}
	if doc.SetText(fields()[0], "10") == nil {
		t.Fatal("10 is too much")
	}
	if all := asked(); len(all) != 1 || !strings.Contains(all[0].Text, "9") {
		t.Fatal(all)
	}
	check(doc.Press(fields()[2]))
	all := asked()
	if len(all) != 1 || all[0].Kind != Submit || all[0].Text != "https://example.org/" || fields()[0].Value != "" {
		t.Fatal(all)
	}
	check(doc.SetText(fields()[0], "5"))
	body, err := doc.Submission(all[0])
	check(err)
	if string(body) != "a=5&total=15" {
		t.Fatal(string(body))
	}
	check(doc.Reset())
	if value := fields()[0].Value; value != "" {
		t.Fatal(value)
	}
}
