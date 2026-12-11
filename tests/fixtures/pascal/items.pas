{ XRef - an objfpc Free Pascal program for string references, string stores, typed results and globals.
  Copyright (c) 2026 Alexander Panasenko
  Contact: alex@prod.codes
  Author: https://prod.codes/about/
  Project: https://github.com/alex09x/xref
  SPDX-License-Identifier: MIT OR Apache-2.0

  Each shape comes from an issue: a UnicodeString constant passed to a procedure (#406), characters
  stored into a string after it is made unique (#407), fields written through a result whose DWARF
  type is a class (#408) and unit-level variables that DWARF names (#409). }
program stock;

{$mode objfpc}
{$H+}

type
  TItem = class
  public
    Name: UnicodeString;
    Price: Int64;
    Found: Boolean;
    Hits: LongInt;
  end;

  TItems = class
  private
    FList: array of TItem;
  public
    function ItemByName(const AName: UnicodeString): TItem;
    procedure Add(const AName: UnicodeString);
  end;

var
  Items: TItems;
  Turnover: Int64;
  Threshold: LongInt;
  Verbose: Boolean;

function TItems.ItemByName(const AName: UnicodeString): TItem;
var
  I: Integer;
begin
  for I := 0 to High(FList) do
    if FList[I].Name = AName then
      Exit(FList[I]);
  Result := nil;
end;

procedure TItems.Add(const AName: UnicodeString);
var
  Item: TItem;
begin
  Item := TItem.Create;
  Item.Name := AName;
  SetLength(FList, Length(FList) + 1);
  FList[High(FList)] := Item;
end;

procedure Note(const AText: UnicodeString);
begin
  if Length(AText) > Threshold then
    Inc(Turnover);
end;

procedure Report;
begin
  Note('order book snapshot');
  if Verbose then
    Note('verbose report');
end;

function Tag(Kind: Integer): UnicodeString;
begin
  Result := 'xxxx';
  Result[1] := 'a';
  Result[2] := 'a';
  Result[3] := 'a';
  if Kind = 0 then
    Result[4] := '1'
  else if Kind = 1 then
    Result[4] := '2'
  else
    Result[4] := '3';
end;

procedure SetPrice(const AName: UnicodeString; APrice: Int64);
var
  Item: TItem;
begin
  Item := Items.ItemByName(AName);
  if Item <> nil then
  begin
    Item.Price := APrice;
    Item.Found := True;
    Inc(Item.Hits);
  end;
end;

begin
  Threshold := ParamCount;
  Verbose := ParamCount > 2;
  Items := TItems.Create;
  Items.Add('alpha');
  Items.Add('beta');
  SetPrice('beta', 42);
  Report;
  WriteLn(Tag(ParamCount), ' ', Turnover);
end.
